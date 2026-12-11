//! rs-arrow 레인에서 더한 몹: 동굴 거미(vm)·좀벌레(vz)·엔더 진드기(vp)·버섯소(tr)·오징어(tx)·박쥐(tk)·
//! 철 골렘(ty)·눈 골렘(tw)·주민(wi, 마을 없이). 몹별 작업·틱 끼움·떨굼·저장·메타데이터·쓰기·골렘 만들기.
//! 기존 몹 파일(ai/living/store/track)은 여기를 부르는 한두 줄만 갖는다.

use super::ai::{self, Task};
use super::blocks::floor;
use super::phys::{mc_cos, mc_sin, wrap180, DVec3};
use super::rand::JRand;
use super::{Ctx, Extra, Fx, Kind, Mob};
use crate::nbt::{Compound, Tag};
use crate::proto::{Item, Out};
use crate::server::Server;

/// 새 몹 종류별 상태
#[derive(Clone, Debug)]
pub enum MoreExtra {
    /// tk: 16 깃발 1 = 매달림, 날아갈 자리
    Bat { hanging: bool, spot: Option<(i32, i32, i32)> },
    /// tx: 몸 돌기(bl)·돌기 빠르기(bq)·추진(bp)·회전 속도(br)·방향(bs bt bu)·기울기(a)
    Squid { rot: f32, rot_speed: f32, push: f32, spin: f32, dir: (f32, f32, f32), pitch: f32 },
    /// ty: 공격 틱(c)·장미(bm)·사람이 만듦(메타 16 깃발 1) / tw 눈 골렘은 깃발 없음
    /// ty: c 공격 틱, bm 꽃 틱, PlayerCreated, b 마을 확인 틱, a 마을 (번호)
    Golem { attack: i32, rose: i32, player_created: bool, home_div: i32, village: Option<u32> },
    /// vp: Lifetime, PlayerSpawned
    Endermite { lifetime: i32, player_spawned: bool },
    /// wi: 직업 (메타 16 int), 나이 (ageable 12), 거래 (rs-trade — trade.rs)
    Villager { profession: i32, age: i32, trades: crate::trade::VillagerTrades, st: super::villager::VState },
    /// wd: 마녀 — bm 마시는 틱, 자기 효과 틱 (more2.rs)
    Witch(super::more2::Witch),
}

/// Mob::new 에서: 새 종류의 처음 상태
pub fn extra_for(kind: Kind, rng: &mut JRand) -> Option<Extra> {
    Some(match kind {
        Kind::CaveSpider => Extra::Spider,
        Kind::Silverfish => Extra::None,
        Kind::Endermite => Extra::More(MoreExtra::Endermite { lifetime: 0, player_spawned: false }),
        Kind::Bat => Extra::More(MoreExtra::Bat { hanging: true, spot: None }),
        Kind::Squid => {
            // tx 생성자: V.setSeed(1 + eid) 다음 bq = 1/(rand+1)×0.2 — eid 씨앗은 정품 엔티티 번호라 그대로 못 맞춘다 (몹 씨앗으로)
            let rot_speed = 1.0 / (rng.next_float() + 1.0) * 0.2;
            Extra::More(MoreExtra::Squid { rot: 0.0, rot_speed, push: 0.0, spin: 0.0, dir: (0.0, 0.0, 0.0), pitch: 0.0 })
        }
        Kind::IronGolem | Kind::SnowGolem => Extra::More(MoreExtra::Golem { attack: 0, rose: 0, player_created: false, home_div: 0, village: None }),
        Kind::Villager => Extra::More(MoreExtra::Villager { profession: 0, age: 0, trades: Default::default(), st: Default::default() }),
        Kind::Witch => Extra::More(MoreExtra::Witch(super::more2::Witch::default())),
        _ => return None,
    })
}

// ───────── 작업 ─────────

#[derive(Clone, Debug)]
pub enum MoreTask {
    /// vz.b: 맞으면 20틱 뒤 둘레 좀벌레 돌을 깨워 부른다 (mutex 0)
    SilverfishSummon { timer: i32 },
    /// vz.a (rz 1.0, 10 을 이은 것, mutex 1): 길이 없고 대상 없으면 1/10 로 한 방향 돌에 숨는다
    SilverfishHide { inner: Box<Task>, dir: usize, hide: bool },
    /// qs EntityAIAvoidEntity: 종류, 거리, 먼/가까운 속도. untamed 면 길든 오셀롯은 안 피한다
    Avoid { what: fn(&super::Ent) -> bool, dist: f32, far: f64, near: f64, from: Option<i32>, t: DVec3, untamed: bool },
    /// rq EntityAIMoveTowardsTarget (철 골렘 0.9, 32)
    TowardsTarget { speed: f64, dist: f32, t: DVec3 },
    /// tx.a 오징어 헤엄 (mutex 0)
    SquidSwim,
    /// se EntityAISit (mutex 5): 명령 깃발
    Sit { order: bool },
    /// rb EntityAIFollowOwner (1.0, 10, 2) (mutex 3)
    FollowOwner { speed: f64, min: f32, max: f32, timer: i32, saved_avoid: bool, owner: Option<i32> },
    /// qt EntityAIBeg (8) (mutex 2)
    Beg { range: f32, player: Option<i32>, timer: i32 },
    /// sr OwnerHurtByTarget / ss OwnerHurtTarget (mutex 1): 마지막으로 본 주인 틱 (c)
    OwnerHurtBy { seen: u64, pending: Option<(i32, u64)>, t: ai::TargetBase },
    OwnerHurt { seen: u64, pending: Option<(i32, u64)>, t: ai::TargetBase },
    /// tu.h 당근 먹기 (mutex 5)
    RabbitEat { target: Option<(i32, i32, i32)>, timer: i32 },
    /// sd 말 길들이기 (mutex 1) — 50틱마다 (more2::horse_tame_tick 은 틱 끼움에서)
    HorseTame,
    /// sl EntityAIDefendVillage (st(골렘, false, true), mutex 1): 고른 대상
    DefendVillage { pick: Option<i32>, t: ai::TargetBase },
    /// rn EntityAIMoveThroughVillage (mutex 1): 밤에만이면 낮엔 안 함, 들른 문(최대 16), 고른 문·길
    VillageWalk { speed: f64, night_only: bool, visited: Vec<(i32, i32, i32)>, door: Option<(i32, i32, i32)>, path: Option<super::path::Path> },
    /// rt EntityAILookAtVillager (mutex 3): 꽃 주는 상대 주민, 남은 틱
    OfferRose { villager: Option<i32>, timer: i32 },
    /// sg EntityAIFollowGolem (주민, mutex 3): 꽃 든 골렘, 받으러 갈 틱, 가는 중
    TakeRose { golem: Option<i32>, at: i32, going: bool },
    /// si EntityAITradePlayer (mutex 5): 거래 중 멈춤
    TradeStop,
    /// rj EntityAILookAtTradePlayer (ri(wn, 8), mutex 2): 대상 = 거래 상대
    WatchTrader { inner: Box<ai::Task> },
    /// rg EntityAIWatchClosest2 (ri 와 같고 mutex 3)
    WatchClosest2 { inner: Box<ai::Task> },
    /// ri(ps.class) — 플레이어가 아닌 종류: adm.a(Class, aabb.b(r, 3, r), 나) findNearestEntityWithinAABB (mutex 2, 나머지는 ri 그대로)
    WatchLiving { inner: Box<ai::Task> },
    /// rm EntityAIMoveIndoors (mutex 1): 고른 문, 지난번 안쪽 칸 (x, z)
    MoveIndoors { door: Option<super::villager::DoorView>, last: Option<(i32, i32)> },
    /// sb EntityAIRestrictOpenDoor (mutex 0)
    RestrictDoor { village: u32, door: Option<super::villager::DoorView> },
    /// ru EntityAIOpenDoor (qx, mutex 0): 닫기, 남은 틱, 문 칸, 지나감, 처음 방향
    OpenDoor { close: bool, timer: i32, door: (i32, i32, i32), passed: bool, dx: f32, dz: f32 },
    /// rw EntityAIPlay (mutex 1): 아기 주민 놀기
    Play { speed: f64, friend: Option<i32>, timer: i32 },
    /// qw EntityAIControlledByPlayer (돼지, mutex 7)
    PigControl(super::pig::Control),
    /// vo.b 엔더맨 쳐다본 플레이어 대상 (sp, mutex 1)
    EndermanStare(super::enderman::Stare),
    /// vo.a 블록 내려놓기 · vo.c 블록 집기 (rd, mutex 0 — b() 는 a() 를 다시 굴림)
    EndermanPlace,
    EndermanTake,
}

impl MoreTask {
    pub fn mutex(&self) -> u32 {
        match self {
            MoreTask::SilverfishSummon { .. } | MoreTask::SquidSwim => 0,
            MoreTask::SilverfishHide { .. } | MoreTask::Avoid { .. } | MoreTask::TowardsTarget { .. } => 1,
            MoreTask::Sit { .. } => 5,
            MoreTask::RabbitEat { .. } => 5,
            MoreTask::FollowOwner { .. } => 3,
            MoreTask::Beg { .. } => 2,
            MoreTask::OwnerHurtBy { .. } | MoreTask::OwnerHurt { .. } | MoreTask::HorseTame | MoreTask::DefendVillage { .. } | MoreTask::VillageWalk { .. } => 1,
            MoreTask::OfferRose { .. } | MoreTask::TakeRose { .. } | MoreTask::WatchClosest2 { .. } => 3,
            MoreTask::TradeStop => 5,
            MoreTask::WatchTrader { .. } | MoreTask::WatchLiving { .. } => 2,
            MoreTask::MoveIndoors { .. } | MoreTask::Play { .. } => 1,
            MoreTask::RestrictDoor { .. } | MoreTask::OpenDoor { .. } => 0,
            MoreTask::PigControl(_) => 7,
            MoreTask::EndermanStare(_) => 1,
            MoreTask::EndermanPlace | MoreTask::EndermanTake => 0,
        }
    }
}

fn zombie(e: &super::Ent) -> bool {
    e.kind == Some(Kind::Zombie)
}

/// 새 종류의 작업 목록 (몹 생성자 this.i.a / this.bi.a). 다룬 종류면 true
pub fn setup_tasks(m: &mut Mob) -> bool {
    if m.kind == Kind::Wolf {
        wolf_tasks(m);
        return true;
    }
    let wander = |speed: f64| Task::Wander { speed, chance: 120, t: DVec3::ZERO, must: false };
    let watch = |range: f32| Task::Watch { range, chance: 0.02, target: None, time: 0 };
    let idle = || Task::LookIdle { dx: 0.0, dz: 0.0, time: 0 };
    let melee = |speed: f64, long: bool, players_only: bool| Task::Melee { speed, long_memory: long, only: if players_only { Some(ai::is_player) } else { None }, delay: 0, cooldown: 0, last: DVec3::ZERO, spider: false, checked: 0, ticks: 0 };
    let hurt = |call_help: bool| Task::HurtBy { call_help, seq: 0, t: ai::TargetBase { check_sight: false, unseen: 0 } };
    let nearest = |check_sight: bool, filter: Option<fn(&super::Ent) -> bool>| Task::Nearest { chance: 10, check_sight, spider: false, sheep: false, filter, found: None, t: ai::TargetBase { check_sight, unseen: 0 } };
    let (t, g) = (&mut m.tasks, &mut m.targets);
    match m.kind {
        Kind::CaveSpider => {
            // vm 은 wc 생성자 그대로 (골렘 근접·골렘 대상 포함)
            ai::spider_tasks(t, g);
            m.b.climber = true;
        }
        Kind::Silverfish => {
            t.add(1, Task::Swim);
            t.add(3, Task::More(MoreTask::SilverfishSummon { timer: 0 }));
            t.add(4, melee(1.0, false, true));
            t.add(5, Task::More(MoreTask::SilverfishHide { inner: Box::new(Task::Wander { speed: 1.0, chance: 10, t: DVec3::ZERO, must: false }), dir: 0, hide: false }));
            g.add(1, hurt(true));
            g.add(2, nearest(true, None));
        }
        Kind::Endermite => {
            t.add(1, Task::Swim);
            t.add(2, melee(1.0, false, true));
            t.add(3, wander(1.0));
            t.add(7, watch(8.0));
            t.add(8, idle());
            g.add(1, hurt(true));
            g.add(2, nearest(true, None));
        }
        Kind::Mooshroom => {
            // tr 은 to 생성자 그대로 (to: 0 수영, 1 겁 2.0, 2 짝, 3 유혹 밀 1.25, 4 부모 1.25, 5 돌기, 6 보기 6, 7 두리번)
            t.add(0, Task::Swim);
            t.add(1, Task::Panic { speed: 2.0, t: DVec3::ZERO });
            t.add(2, Task::Mate { speed: 1.0, partner: None, delay: 0 });
            t.add(3, Task::Tempt { speed: 1.25, item: 296, player: None, delay: 0, running: false, saved_avoid: false });
            t.add(4, Task::FollowParent { speed: 1.25, parent: None, delay: 0 });
            t.add(5, wander(1.0));
            t.add(6, watch(6.0));
            t.add(7, idle());
            m.nav.flags.avoid_water = true;
        }
        Kind::Squid => t.add(0, Task::More(MoreTask::SquidSwim)),
        Kind::Bat => {}
        Kind::IronGolem => {
            // ty: 1 근접(긴 기억), 2 대상 쪽 0.9/32, 3 마을 지나기(rn 0.6, 밤만)·4 집으로(rp 1.0)·5 주민에게 꽃(rt), 6 돌기 0.6, 7 보기 6, 8 두리번
            // 대상: 1 마을 지키기 (sl), 2 맞으면, 3 가까운 IMob (크리퍼 빼고, 10, 보지 않아도, 가까이)
            t.add(1, melee(1.0, true, false));
            t.add(2, Task::More(MoreTask::TowardsTarget { speed: 0.9, dist: 32.0, t: DVec3::ZERO }));
            t.add(3, Task::More(MoreTask::VillageWalk { speed: 0.6, night_only: true, visited: Vec::new(), door: None, path: None }));
            t.add(4, Task::Villager(super::villager::VTask::Restrict { speed: 1.0, t: DVec3::ZERO }));
            t.add(5, Task::More(MoreTask::OfferRose { villager: None, timer: 0 }));
            t.add(6, wander(0.6));
            t.add(7, watch(6.0));
            t.add(8, idle());
            g.add(1, Task::More(MoreTask::DefendVillage { pick: None, t: ai::TargetBase { check_sight: false, unseen: 0 } }));
            g.add(2, hurt(false));
            g.add(3, nearest(false, Some(|e| e.kind.is_some_and(|k| k.imob() && k != Kind::Creeper))));
            m.nav.flags.avoid_water = true;
        }
        Kind::SnowGolem => {
            t.add(1, Task::Arrow { speed: 1.25, min: 20, max: 20, range: 10.0, target: None, timer: -1, seen: 0 });
            t.add(2, wander(1.0));
            t.add(3, watch(6.0));
            t.add(4, idle());
            g.add(1, Task::Nearest { chance: 10, check_sight: true, spider: false, sheep: false, filter: Some(|e| e.kind.is_some_and(|k| k.imob())), found: None, t: ai::TargetBase { check_sight: true, unseen: 0 } });
            m.nav.flags.avoid_water = true;
        }
        Kind::Witch => {
            // wd 생성자: 1 수영, 2 화염구(물약) 1.0·60·10, 2 돌기 1.0, 3 플레이어 보기 8, 3 두리번
            // 대상: 1 맞으면 (부르기 없음), 2 플레이어
            t.add(1, Task::Swim);
            t.add(2, Task::Arrow { speed: 1.0, min: 60, max: 60, range: 10.0, target: None, timer: -1, seen: 0 });
            t.add(2, wander(1.0));
            t.add(3, watch(8.0));
            t.add(3, idle());
            g.add(1, hurt(false));
            // wd 생성자: 2 sp(wn, true) — 보이는 플레이어
            g.add(2, nearest(true, None));
        }
        Kind::Ocelot => {
            // ts 생성자: 1 수영, 2 플레이어 피하기 (16, 0.8, 1.33 — 길들면 안 함), 3 생선 유혹 0.6,
            // 5 주인 따라가기 (1.0, 10, 5), 6 고양이 앉기(없음), 7 도약 0.3, 8 고양이 공격, 9 짝 0.8, 10 돌기 0.8, 11 플레이어 보기 10
            // 대상: sq 닭 (보지 않아도)
            t.add(1, Task::Swim);
            t.add(2, Task::More(MoreTask::Avoid { what: |e| e.player, dist: 16.0, far: 0.8, near: 1.33, from: None, t: DVec3::ZERO, untamed: true }));
            t.add(3, Task::Tempt { speed: 0.6, item: 349, player: None, delay: 0, running: false, saved_avoid: false });
            t.add(5, Task::More(MoreTask::FollowOwner { speed: 1.0, min: 10.0, max: 5.0, timer: 0, saved_avoid: false, owner: None }));
            t.add(7, Task::Leap { vy: 0.3, target: None });
            t.add(8, melee(1.0, false, false));
            t.add(9, Task::Mate { speed: 0.8, partner: None, delay: 0 });
            t.add(10, wander(0.8));
            t.add(11, watch(10.0));
            g.add(1, Task::Nearest { chance: 10, check_sight: false, spider: false, sheep: false, filter: Some(|e| e.kind == Some(Kind::Chicken)), found: None, t: ai::TargetBase { check_sight: false, unseen: 0 } });
            m.nav.flags.avoid_water = true;
        }
        Kind::Rabbit => {
            // tu 생성자: 1 수영·겁 1.33, 3 짝 0.8, 4 늑대 피하기 (16, 1.33, 1.33), 5 당근 먹기·돌기 0.6, 11 플레이어 보기 10
            t.add(1, Task::Swim);
            t.add(1, Task::Panic { speed: 1.33, t: DVec3::ZERO });
            // 2 유혹: 당근(391)·금당근(396)·민들레(37) 1.0
            t.add(2, Task::Tempt { speed: 1.0, item: 391, player: None, delay: 0, running: false, saved_avoid: false });
            t.add(2, Task::Tempt { speed: 1.0, item: 396, player: None, delay: 0, running: false, saved_avoid: false });
            t.add(2, Task::Tempt { speed: 1.0, item: 37, player: None, delay: 0, running: false, saved_avoid: false });
            t.add(3, Task::Mate { speed: 0.8, partner: None, delay: 0 });
            t.add(4, Task::More(MoreTask::Avoid { what: |e| e.kind == Some(Kind::Wolf), dist: 16.0, far: 1.33, near: 1.33, from: None, t: DVec3::ZERO, untamed: false }));
            t.add(5, Task::More(MoreTask::RabbitEat { target: None, timer: 0 }));
            t.add(5, wander(0.6));
            t.add(11, watch(10.0));
            m.nav.flags.avoid_water = true;
        }
        Kind::Horse => {
            // tp 생성자: 0 수영, 1 겁 1.2·길들이기(sd), 2 짝 1.0, 4 부모 따라가기 1.0, 6 돌기 0.7, 7 플레이어 보기 6, 8 두리번
            t.add(0, Task::Swim);
            t.add(1, Task::Panic { speed: 1.2, t: DVec3::ZERO });
            t.add(1, Task::More(MoreTask::HorseTame));
            t.add(2, Task::Mate { speed: 1.0, partner: None, delay: 0 });
            t.add(4, Task::FollowParent { speed: 1.0, parent: None, delay: 0 });
            t.add(6, wander(0.7));
            t.add(7, watch(6.0));
            t.add(8, idle());
        }
        Kind::Villager => {
            // wi: 0 수영, 1 좀비 피하기 (8, 0.6, 0.6), 5 집 쪽으로(rp 0.6)·6 짝(rk)·9 먹을거리 나누기(sj) — villager.rs,
            // 1 거래 멈춤(si)·거래 상대 보기(rj)·2 집 안으로(rm)·3 문 제한(sb)·4 문 열기(ru)·7 골렘 꽃(sg) — villager::base_tasks, 9 플레이어 보기 (rg 3, 1.0), 9 돌기 0.6, 10 몹 보기 8
            t.add(0, Task::Swim);
            t.add(1, Task::More(MoreTask::Avoid { what: zombie, dist: 8.0, far: 0.6, near: 0.6, from: None, t: DVec3::ZERO, untamed: false }));
            super::villager::base_tasks(t);
            t.add(9, Task::More(MoreTask::WatchClosest2 { inner: Box::new(Task::Watch { range: 3.0, chance: 1.0, target: None, time: 0 }) }));
            t.add(9, wander(0.6));
            // 10 ri(ps, 8): 플레이어가 아닌 몹을 본다
            t.add(10, Task::More(MoreTask::WatchLiving { inner: Box::new(watch(8.0)) }));
            m.nav.flags.break_doors = true;
        }
        _ => return false,
    }
    true
}

fn can_hold_silverfish(state: u16) -> Option<u16> {
    // ahz.d canContainSilverfish + ahz.a.a forModelBlock: 돌(0) → 0, 조약돌 → 1, 석재 벽돌 0/1/2/3 → 2/3/4/5
    match (state >> 4, state & 15) {
        (1, 0) => Some(0),
        (4, _) => Some(1),
        (98, m) if m < 4 => Some(2 + m),
        _ => None,
    }
}

/// cq.a(Random) EnumFacing.random — 정품 값 순서 DOWN UP NORTH SOUTH WEST EAST
const FACES: [(i32, i32, i32); 6] = [(0, -1, 0), (0, 1, 0), (0, 0, -1), (0, 0, 1), (-1, 0, 0), (1, 0, 0)];

fn hide_pos(m: &Mob, dir: usize) -> (i32, i32, i32) {
    let f = FACES[dir];
    (floor(m.b.pos.x) + f.0, floor(m.b.pos.y + 0.5) + f.1, floor(m.b.pos.z) + f.2)
}

pub fn should(t: &mut MoreTask, m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) -> bool {
    if let Some(v) = wolf_should(t, m, c) {
        return v;
    }
    match t {
        MoreTask::SilverfishSummon { timer } => *timer > 0,
        MoreTask::SilverfishHide { inner, dir, hide } => {
            if m.attack_target.is_some() || !m.nav.no_path() {
                return false;
            }
            if m.rng.next_int_n(10) == 0 {
                *dir = m.rng.next_int_n(6) as usize;
                let p = hide_pos(m, *dir);
                if can_hold_silverfish(c.block(p.0, p.1, p.2)).is_some() {
                    *hide = true;
                    return true;
                }
            }
            *hide = false;
            ai::should(inner, m, c, fx)
        }
        MoreTask::Avoid { what, dist, from, t, untamed, .. } => {
            // ts: 길든 고양이는 플레이어를 안 피한다
            if *untamed && tamed(m) {
                return false;
            }
            let bb = m.b.bb.grow(*dist as f64, 3.0, *dist as f64);
            // qs: 목록의 첫 번째 (정품 순서는 청크 엔티티 순서 — 여기선 가장 가까운 것, 다른 점)
            let mut best: Option<(f64, super::Ent)> = None;
            let me = m.eid;
            let cands: Vec<super::Ent> = c.ents.iter().filter(|e| e.alive && e.eid != me && what(e) && bb.intersects(&e.bb)).cloned().collect();
            for e in cands {
                // qs 술어: 보이는 것만 (ta.a canSee)
                if !m.can_see(c, &e) {
                    continue;
                }
                let d = m.dist_sq_ent(&e);
                if best.as_ref().is_none_or(|b| d < b.0) {
                    best = Some((d, e));
                }
            }
            let Some((_, e)) = best else { return false };
            let away = DVec3::new(m.b.pos.x - e.pos.x, m.b.pos.y - e.pos.y, m.b.pos.z - e.pos.z);
            let Some(v) = ai::random_target(m, c, 16, 7, Some(away)) else { return false };
            if super::dist_sq(e.pos, v) < m.dist_sq_ent(&e) {
                return false;
            }
            *t = v;
            *from = Some(e.eid);
            m.move_to(c, v.x, v.y, v.z, 1.0)
        }
        MoreTask::TowardsTarget { dist, t, .. } => {
            let Some(e) = m.attack_target.and_then(|e| c.ent(e)).cloned() else { return false };
            if m.dist_sq_ent(&e) > (*dist * *dist) as f64 {
                return false;
            }
            let to = DVec3::new(e.pos.x - m.b.pos.x, e.pos.y - m.b.pos.y, e.pos.z - m.b.pos.z);
            match ai::random_target(m, c, 16, 7, Some(to)) {
                Some(v) => {
                    *t = v;
                    true
                }
                None => false,
            }
        }
        MoreTask::VillageWalk { night_only, visited, door, path, .. } => {
            // rn.f(): 16개 넘으면 맨 앞을 뺀다
            if visited.len() > 15 {
                visited.remove(0);
            }
            if *night_only && c.daytime() {
                return false;
            }
            let here = (floor(m.b.pos.x), floor(m.b.pos.y), floor(m.b.pos.z));
            let Some(doors) = super::villager::doors_near(here) else { return false };
            // rn.a(tf): 들르지 않은 문 중 가장 가까운 것 (te.b 거리², 작을 때만 바꿈)
            let mut best: Option<(i32, i32, i32)> = None;
            let mut bd = i32::MAX;
            for d in doors {
                let dd = ((d.0 - here.0).pow(2) + (d.1 - here.1).pow(2) + (d.2 - here.2).pow(2)) as i32;
                if dd < bd && !visited.contains(&d) {
                    best = Some(d);
                    bd = dd;
                }
            }
            let Some(d) = best else { return false };
            *door = Some(d);
            let saved = m.nav.flags.enter_doors;
            m.nav.flags.enter_doors = false;
            *path = m.path_to_pos(c, d);
            m.nav.flags.enter_doors = saved;
            if path.is_some() {
                return true;
            }
            let toward = DVec3::new(d.0 as f64 - m.b.pos.x, d.1 as f64 - m.b.pos.y, d.2 as f64 - m.b.pos.z);
            let Some(v) = ai::random_target(m, c, 10, 7, Some(toward)) else { return false };
            m.nav.flags.enter_doors = false;
            *path = m.path_to_pos(c, (floor(v.x), v.y as i32, floor(v.z)));
            m.nav.flags.enter_doors = saved;
            path.is_some()
        }
        MoreTask::OfferRose { villager, .. } => {
            if !c.daytime() || m.rng.next_int_n(8000) != 0 {
                return false;
            }
            // adm.a(Class, aug, pk) findNearestEntityWithinAABB: 상자 (6, 2, 6) 안 주민 중 가장 가까운 것
            let bb = m.b.bb.grow(6.0, 2.0, 6.0);
            let me = m.b.pos;
            let mut best: Option<(f64, i32)> = None;
            for e in c.ents.iter().filter(|e| e.alive && e.kind == Some(Kind::Villager) && bb.intersects(&e.bb)) {
                let d = super::dist_sq(e.pos, me);
                if best.is_none_or(|b| d <= b.0) {
                    best = Some((d, e.eid));
                }
            }
            *villager = best.map(|b| b.1);
            villager.is_some()
        }
        MoreTask::TakeRose { golem, .. } => {
            let child = super::villager::state(m).is_some() && m.child();
            if !child || !c.daytime() {
                return false;
            }
            let bb = m.b.bb.grow(6.0, 2.0, 6.0);
            *golem = c.ents.iter().find(|e| e.alive && e.kind == Some(Kind::IronGolem) && bb.intersects(&e.bb) && e.rose > 0).map(|e| e.eid);
            golem.is_some()
        }
        MoreTask::TradeStop => trade_stop_should(m, c),
        MoreTask::WatchTrader { inner } => {
            // rj.a: co() 면 대상 = 거래 상대
            let Some(p) = crate::container::customer_of(m.eid) else { return false };
            if let ai::Task::Watch { target, .. } = inner.as_mut() {
                *target = Some(p);
            }
            true
        }
        MoreTask::WatchClosest2 { inner } => ai::should(inner, m, c, fx),
        MoreTask::WatchLiving { inner } => {
            let ai::Task::Watch { range, chance, target, .. } = inner.as_mut() else { return false };
            if m.rng.next_float() >= *chance {
                return false;
            }
            // ri.a: u() 가 있으면 넣었다가 곧바로 아래 검색 결과로 덮어쓴다 (정품 그대로)
            let r = *range as f64;
            let bb = m.b.bb.grow(r, 3.0, r);
            let mut best: Option<(i32, f64)> = None;
            // ps EntityLiving = 몹 (플레이어·갑옷 거치대는 아님). 같은 거리면 뒤의 것 (!(d > best)). 목록 순서는 청크 엔티티 순서 — 여기선 c.ents 순서 (미확인)
            for e in c.ents.iter().filter(|e| e.alive && !e.player && e.kind.is_some() && e.eid != m.eid && bb.intersects(&e.bb)) {
                let d = m.dist_sq_ent(e);
                if best.is_none_or(|(_, b)| !(d > b)) {
                    best = Some((e.eid, d));
                }
            }
            *target = best.map(|b| b.0);
            target.is_some()
        }
        MoreTask::MoveIndoors { door, last } => {
            let p = (floor(m.b.pos.x), floor(m.b.pos.y), floor(m.b.pos.z));
            let rain_here = c.raining && {
                let b = c.w.chunks.get(&(p.0 >> 4, p.2 >> 4)).map(|ch| ch.biome(p.0 & 15, p.2 & 15)).unwrap_or(0xFF);
                b != 0xFF && crate::fishing::biome_can_rain(b)
            };
            // (밤 || 비 && 이 바이옴은 번개 안 침) && 하늘 있는 차원 — 미확인: 번개 가능 = 비 오는 바이옴(눈 바이옴 아님)으로 봄
            if !((!c.daytime() || c.raining && !rain_here) && c.w.dim != -1) {
                return false;
            }
            if m.rng.next_int_n(50) != 0 {
                return false;
            }
            if let Some((lx, lz)) = *last {
                let d = (lx as f64 - m.b.pos.x).powi(2) + (lz as f64 - m.b.pos.z).powi(2);
                if d < 4.0 {
                    return false;
                }
            }
            let Some((_, doors)) = super::villager::village_doors(p, 14) else { return false };
            // tf.c(cj): 256 넘게 멀면 거리×1000, 아니면 열기 제한 수 — 가장 작은 것
            let mut best = None;
            let mut bk = i32::MAX;
            for d in doors {
                let mut k = d.dist_door(p);
                if k > 256 {
                    k *= 1000;
                } else {
                    k = d.openings;
                }
                if k < bk {
                    best = Some(d);
                    bk = k;
                }
            }
            *door = best;
            door.is_some()
        }
        MoreTask::RestrictDoor { village, door } => {
            if c.daytime() {
                return false;
            }
            let p = (floor(m.b.pos.x), floor(m.b.pos.y), floor(m.b.pos.z));
            let Some((vid, doors)) = super::villager::village_doors(p, 16) else { return false };
            // tf.b(cj): 문 자리가 가장 가까운 문
            let mut best = None;
            let mut bd = i32::MAX;
            for d in doors {
                let k = d.dist_door(p);
                if k < bd {
                    best = Some(d);
                    bd = k;
                }
            }
            *village = vid;
            *door = best;
            best.is_some_and(|d| (d.dist_inside(p) as f64) < 2.25)
        }
        MoreTask::OpenDoor { door, .. } => {
            // qx.a: 옆으로 막혔고, 길이 있고 안 끝났고, 문 들어가기 켜짐
            if !m.b.collided_h || !m.nav.flags.enter_doors {
                return false;
            }
            let Some(path) = m.nav.path.clone().filter(|p| !p.finished()) else { return false };
            let wood_door = |c: &Ctx, b: (i32, i32, i32)| matches!(c.block(b.0, b.1, b.2) >> 4, 64 | 193..=197);
            for i in 0..(path.index + 2).min(path.len) {
                let pt = path.points[i];
                let b = (pt.0, pt.1 + 1, pt.2);
                let d = (b.0 as f64 - m.b.pos.x).powi(2) + (b.2 as f64 - m.b.pos.z).powi(2);
                if !(d > 2.25) && wood_door(c, b) {
                    *door = b;
                    return true;
                }
            }
            let b = (floor(m.b.pos.x), floor(m.b.pos.y) + 1, floor(m.b.pos.z));
            *door = b;
            wood_door(c, b)
        }
        MoreTask::Play { friend, .. } => {
            if !m.child() || m.rng.next_int_n(400) != 0 {
                return false;
            }
            let bb = m.b.bb.grow(6.0, 3.0, 6.0);
            let me = m.b.pos;
            let mut bd = f64::MAX;
            for e in c.ents.iter().filter(|e| e.eid != m.eid && e.alive && e.kind == Some(Kind::Villager) && bb.intersects(&e.bb)) {
                if !super::villager::playing(e.eid) && e.child {
                    let d = super::dist_sq(e.pos, me);
                    if !(d > bd) {
                        bd = d;
                        *friend = Some(e.eid);
                    }
                }
            }
            if friend.is_none() && ai::random_target(m, c, 16, 3, None).is_none() {
                return false;
            }
            true
        }
        MoreTask::SquidSwim => true,
        MoreTask::RabbitEat { target, .. } => {
            if m.kind != Kind::Rabbit {
                return false;
            }
            let mut t = *target;
            let ok = super::more2::rabbit_eat_should(m, c, &mut t);
            *target = t;
            ok
        }
        MoreTask::HorseTame => {
            m.kind == Kind::Horse && super::more2::horse_needs_taming(m)
        }
        MoreTask::PigControl(s) => super::pig::should(s, m, c),
        MoreTask::EndermanStare(s) => super::enderman::stare_should(s, m, c),
        MoreTask::EndermanPlace => super::enderman::place_should(m, c),
        MoreTask::EndermanTake => super::enderman::take_should(m, c),
        _ => false,
    }
}

pub fn cont(t: &mut MoreTask, m: &mut Mob, c: &Ctx) -> bool {
    if let Some(v) = wolf_cont(t, m, c) {
        return v;
    }
    match t {
        MoreTask::SilverfishSummon { timer } => *timer > 0,
        MoreTask::SilverfishHide { inner, hide, .. } => !*hide && ai::cont(inner, m, c),
        MoreTask::Avoid { .. } => !m.nav.no_path(),
        MoreTask::TowardsTarget { dist, .. } => {
            !m.nav.no_path() && m.attack_target.and_then(|e| c.ent(e)).is_some_and(|e| e.alive && m.dist_sq_ent(e) < (*dist * *dist) as f64)
        }
        MoreTask::VillageWalk { door, .. } => {
            if m.nav.no_path() {
                return false;
            }
            let Some(d) = *door else { return false };
            let f = m.b.width as f64 + 4.0;
            super::dist_sq(m.b.pos, DVec3::new(d.0 as f64, d.1 as f64, d.2 as f64)) > f * f
        }
        MoreTask::OfferRose { timer, .. } => *timer > 0,
        // rd.b() 기본 = a() 다시
        MoreTask::TradeStop => trade_stop_should(m, c),
        MoreTask::WatchTrader { inner } | MoreTask::WatchClosest2 { inner } | MoreTask::WatchLiving { inner } => ai::cont(inner, m, c),
        MoreTask::MoveIndoors { .. } => !m.nav.no_path(),
        MoreTask::RestrictDoor { door, .. } => {
            let p = (floor(m.b.pos.x), floor(m.b.pos.y), floor(m.b.pos.z));
            // 미확인: te.i() 떨어져 나간 문 깃발은 우리 마을에서 늘 거짓 (없는 문은 목록에서 바로 빠짐)
            !c.daytime() && door.is_some_and(|d| d.inside_side(p))
        }
        MoreTask::OpenDoor { close, timer, passed, .. } => *close && *timer > 0 && !*passed,
        MoreTask::Play { timer, .. } => *timer > 0,
        MoreTask::TakeRose { golem, .. } => golem.and_then(|g| c.ent(g)).is_some_and(|g| g.rose > 0),
        MoreTask::SquidSwim => true,
        MoreTask::RabbitEat { target, .. } => {
            target.is_some_and(|(x, y, z)| c.block(x, y, z) == (141 << 4) | 7) && !m.nav.no_path()
        }
        MoreTask::HorseTame => super::more2::horse_needs_taming(m),
        // rd.b() 기본 = a()
        MoreTask::PigControl(s) => super::pig::should(s, m, c),
        MoreTask::EndermanStare(s) => super::enderman::stare_cont(s, m, c),
        MoreTask::EndermanPlace => super::enderman::place_should(m, c),
        MoreTask::EndermanTake => super::enderman::take_should(m, c),
        _ => false,
    }
}

pub fn start(t: &mut MoreTask, m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) {
    if wolf_start(t, m) {
        return;
    }
    match t {
        MoreTask::PigControl(s) => super::pig::start(s),
        MoreTask::EndermanStare(s) => super::enderman::stare_start(s),
        MoreTask::SilverfishHide { inner, dir, hide } => {
            if !*hide {
                ai::start(inner, m, c, fx);
                return;
            }
            let p = hide_pos(m, *dir);
            if let Some(v) = can_hold_silverfish(c.block(p.0, p.1, p.2)) {
                fx.push(Fx::SetBlock { x: p.0, y: p.1, z: p.2, state: (97 << 4) | v, effect: false });
                // pr.y spawnExplosionParticle 는 클라 몫 (서버는 S2A 를 안 보낸다)
                m.removed = true;
            }
        }
        MoreTask::TowardsTarget { speed, t, .. } => {
            let v = *t;
            m.move_to(c, v.x, v.y, v.z, *speed);
        }
        MoreTask::Avoid { t, far, .. } => {
            let v = *t;
            m.move_to(c, v.x, v.y, v.z, *far);
        }
        MoreTask::VillageWalk { speed, path, .. } => {
            let p = path.clone();
            m.set_path(c, p, *speed);
        }
        // rt.c(): 400 틱, ty.a(true) — 꽃 400 + 상태 11
        MoreTask::OfferRose { timer, .. } => {
            *timer = 400;
            if let Extra::More(MoreExtra::Golem { rose, .. }) = &mut m.x {
                *rose = 400;
            }
            fx.push(Fx::Status { eid: m.eid, status: 11 });
        }
        MoreTask::TradeStop => m.nav.clear(),
        MoreTask::WatchTrader { inner } | MoreTask::WatchClosest2 { inner } | MoreTask::WatchLiving { inner } => ai::start(inner, m, c, fx),
        // rm.c(): 안쪽 칸까지 256 넘으면 tc.a(14, 3, 그 쪽) 로, 아니면 칸 가운데로 1.0
        MoreTask::MoveIndoors { door, last } => {
            *last = None;
            if let Some(d) = *door {
                let (ix, iy, iz) = d.inside_pos;
                let dd = (ix as f64 - m.b.pos.x).powi(2) + (iy as f64 - m.b.pos.y).powi(2) + (iz as f64 - m.b.pos.z).powi(2);
                if dd > 256.0 {
                    let toward = DVec3::new(ix as f64 + 0.5 - m.b.pos.x, iy as f64 - m.b.pos.y, iz as f64 + 0.5 - m.b.pos.z);
                    if let Some(v) = ai::random_target(m, c, 14, 3, Some(toward)) {
                        m.move_to(c, v.x, v.y, v.z, 1.0);
                    }
                } else {
                    m.move_to(c, ix as f64 + 0.5, iy as f64, iz as f64 + 0.5, 1.0);
                }
            }
        }
        MoreTask::RestrictDoor { .. } => {
            m.nav.flags.break_doors = false;
            m.nav.flags.enter_doors = false;
        }
        MoreTask::OpenDoor { timer, door, passed, dx, dz, .. } => {
            *passed = false;
            *dx = (door.0 as f32 + 0.5 - m.b.pos.x as f32) as f32;
            *dz = (door.2 as f32 + 0.5 - m.b.pos.z as f32) as f32;
            *timer = 20;
            fx.push(Fx::Door { x: door.0, y: door.1, z: door.2, open: true });
        }
        MoreTask::Play { friend, timer, .. } => {
            if friend.is_some() {
                super::villager::set_playing(m, true);
            }
            *timer = 1000;
        }
        // sg.c(): 받으러 갈 틱 rand(320), 골렘 길 멈춤
        MoreTask::TakeRose { golem, at, going } => {
            *at = m.rng.next_int_n(320);
            *going = false;
            if let Some(g) = *golem {
                fx.push(Fx::Golem { eid: g, stop_nav: true, drop_rose: false });
            }
        }
        _ => {}
    }
}

pub fn reset(t: &mut MoreTask, m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) {
    if wolf_reset(t, m) {
        return;
    }
    match t {
        MoreTask::PigControl(s) => super::pig::reset(s),
        MoreTask::EndermanStare(s) => super::enderman::stare_reset(s, m),
        MoreTask::SilverfishHide { inner, .. } => ai::reset(inner, m, c, fx),
        MoreTask::Avoid { from, .. } => *from = None,
        // rn.d(): 길이 끝났거나 문 4칸 안이면 들른 문에 넣는다
        MoreTask::VillageWalk { door, visited, .. } => {
            if let Some(d) = *door {
                if m.nav.no_path() || super::dist_sq(m.b.pos, DVec3::new(d.0 as f64, d.1 as f64, d.2 as f64)) < 16.0 {
                    visited.push(d);
                }
            }
        }
        // rt.d(): ty.a(false) — 꽃 0, 그래도 상태 11 (정품 그대로)
        MoreTask::OfferRose { villager, .. } => {
            if let Extra::More(MoreExtra::Golem { rose, .. }) = &mut m.x {
                *rose = 0;
            }
            fx.push(Fx::Status { eid: m.eid, status: 11 });
            *villager = None;
        }
        MoreTask::TakeRose { golem, .. } => {
            *golem = None;
            m.nav.clear();
        }
        // si.d(): a_(null) — 미확인: 거래 창은 container 가 쥐고 있어 손님을 비우지 않는다
        MoreTask::TradeStop => {}
        MoreTask::WatchTrader { inner } | MoreTask::WatchClosest2 { inner } | MoreTask::WatchLiving { inner } => ai::reset(inner, m, c, fx),
        MoreTask::MoveIndoors { door, last } => {
            if let Some(d) = door.take() {
                *last = Some((d.inside_pos.0, d.inside_pos.2));
            }
        }
        MoreTask::RestrictDoor { door, .. } => {
            m.nav.flags.break_doors = true;
            m.nav.flags.enter_doors = true;
            *door = None;
        }
        MoreTask::OpenDoor { close, door, .. } => {
            if *close {
                fx.push(Fx::Door { x: door.0, y: door.1, z: door.2, open: false });
            }
        }
        MoreTask::Play { friend, .. } => {
            super::villager::set_playing(m, false);
            *friend = None;
        }
        _ => {}
    }
}

pub fn update(t: &mut MoreTask, m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) {
    if wolf_update(t, m, c) {
        return;
    }
    match t {
        MoreTask::PigControl(s) => super::pig::update(s, m, c, fx),
        MoreTask::EndermanStare(s) => super::enderman::stare_update(s, m, c, fx),
        MoreTask::EndermanPlace => super::enderman::place_update(m, c, fx),
        MoreTask::EndermanTake => super::enderman::take_update(m, c, fx),
        MoreTask::SilverfishSummon { timer } => {
            *timer -= 1;
            if *timer <= 0 {
                // vz.b.e: 0, 1, −1, 2, −2 … 순서로 y ±5, x·z ±10 안의 좀벌레 돌
                let base = (floor(m.b.pos.x), floor(m.b.pos.y), floor(m.b.pos.z));
                let order = |n: i32| {
                    let mut v = vec![0];
                    for k in 1..=n {
                        v.push(k);
                        v.push(-k);
                    }
                    v
                };
                for dy in order(5) {
                    for dx in order(10) {
                        for dz in order(10) {
                            let (x, y, z) = (base.0 + dx, base.1 + dy, base.2 + dz);
                            let s = c.block(x, y, z);
                            if s >> 4 == 97 {
                                if c.griefing {
                                    // adm.b(cj, true) destroyBlock → ahz 떨굼 = 좀벌레 하나
                                    fx.push(Fx::SetBlock { x, y, z, state: 0, effect: true });
                                    let mut n = Mob::new(Kind::Silverfish, x as f64 + 0.5, y as f64, z as f64 + 0.5, m.rng.next_long());
                                    n.place(x as f64 + 0.5, y as f64, z as f64 + 0.5, 0.0, 0.0);
                                    fx.push(Fx::Spawn(Box::new(n)));
                                } else {
                                    let back = match s & 15 {
                                        0 => 1 << 4,
                                        1 => 4 << 4,
                                        k => (98 << 4) | (k - 2).min(3),
                                    };
                                    fx.push(Fx::SetBlock { x, y, z, state: back, effect: false });
                                }
                                if m.rng.next_bool() {
                                    return;
                                }
                            }
                        }
                    }
                }
            }
        }
        MoreTask::SilverfishHide { inner, .. } => ai::update(inner, m, c, fx),
        MoreTask::Avoid { from, far, near, .. } => {
            let Some(e) = from.and_then(|e| c.ent(e)) else { return };
            let sp = if m.dist_sq_ent(e) < 49.0 { *near } else { *far };
            m.nav.speed = sp;
        }
        MoreTask::SquidSwim => {
            if m.entity_age > 100 {
                set_squid_dir(m, (0.0, 0.0, 0.0));
            } else {
                let moving = matches!(&m.x, Extra::More(MoreExtra::Squid { dir, .. }) if dir.0 != 0.0 || dir.1 != 0.0 || dir.2 != 0.0);
                if m.rng.next_int_n(50) == 0 || !m.b.in_water || !moving {
                    let f = m.rng.next_float() * std::f32::consts::PI * 2.0;
                    let dx = mc_cos(f) * 0.2;
                    let dy = -0.1 + m.rng.next_float() * 0.2;
                    let dz = mc_sin(f) * 0.2;
                    set_squid_dir(m, (dx, dy, dz));
                }
            }
            // ---- bug1165 ---- 1.16.5 bav.a (SquidFleeGoal, 우선 1 — 0 의 무작위 헤엄 뒤에 같은 틱에 돌아 방향을 덮는다):
            // canUse = wasTouchingWater(aE) && getLastHurtByMob(cZ) != null && 거리² < 100.
            // tick: 맞힌 쪽 → 나 벡터 v, 나+v 칸이 물(aef.b)이거나 공기(g)면 길이 l>0 일 때 v × (3 − (l>5 이면 (l−5)/5)) (양수일 때만),
            // 공기면 v = v.multiply(0, v.y, 0) (정품 그대로 y 가 제곱됨), 방향 = v/20. 10틱마다 거품 입자(서버 입자 길 없음 — 남은 것)
            if crate::flat::on() && m.b.in_water {
                if let Some(e) = m.revenge.and_then(|r| c.ent(r)) {
                    let p = m.b.pos;
                    let (mut vx, mut vy, mut vz) = (p.x - e.pos.x, p.y - e.pos.y, p.z - e.pos.z);
                    if vx * vx + vy * vy + vz * vz < 100.0 {
                        let (bx, by, bz) = (floor(p.x + vx), floor(p.y + vy), floor(p.z + vz));
                        let raw = c.block(bx, by, bz);
                        let air = raw >> 4 == 0;
                        if air || super::blocks::table().info(raw).mat == super::blocks::MAT_WATER {
                            let l = (vx * vx + vy * vy + vz * vz).sqrt();
                            if l > 0.0 {
                                // 정품은 ☃x.d() (normalize) 결과를 버린다 (dcn 은 불변) → 정규화 없이 곱하기만
                                let mut k = 3.0f32;
                                if l > 5.0 {
                                    k = (k as f64 - (l - 5.0) / 5.0) as f32;
                                }
                                if k > 0.0 {
                                    vx *= k as f64;
                                    vy *= k as f64;
                                    vz *= k as f64;
                                }
                            }
                            if air {
                                vx = 0.0;
                                vy *= vy;
                                vz = 0.0;
                            }
                            set_squid_dir(m, (vx as f32 / 20.0, vy as f32 / 20.0, vz as f32 / 20.0));
                        }
                    }
                }
            }
        }
        MoreTask::TowardsTarget { .. } => {}
        MoreTask::OfferRose { villager, timer } => {
            if let Some(v) = villager.and_then(|v| c.ent(v)).cloned() {
                m.look_at(&v, 30.0, 30.0);
            }
            *timer -= 1;
        }
        MoreTask::WatchTrader { inner } | MoreTask::WatchClosest2 { inner } | MoreTask::WatchLiving { inner } => ai::update(inner, m, c, fx),
        MoreTask::RestrictDoor { village, door } => {
            if let Some(d) = door {
                fx.push(Fx::DoorRestrict { village: *village, door: d.pos });
            }
        }
        MoreTask::OpenDoor { timer, door, passed, dx, dz, .. } => {
            *timer -= 1;
            let f = (door.0 as f32 + 0.5 - m.b.pos.x as f32) as f32;
            let g = (door.2 as f32 + 0.5 - m.b.pos.z as f32) as f32;
            if *dx * f + *dz * g < 0.0 {
                *passed = true;
            }
        }
        MoreTask::Play { speed, friend, timer } => {
            *timer -= 1;
            if let Some(fr) = friend.and_then(|f| c.ent(f)).cloned() {
                if m.dist_sq_ent(&fr) > 4.0 {
                    m.move_to_ent(c, &fr, *speed);
                }
            } else if m.nav.no_path() {
                if let Some(v) = ai::random_target(m, c, 16, 3, None) {
                    m.move_to(c, v.x, v.y, v.z, *speed);
                }
            }
        }
        MoreTask::TakeRose { golem, at, going } => {
            let Some(g) = golem.and_then(|g| c.ent(g)).cloned() else { return };
            m.look_at(&g, 30.0, 30.0);
            if g.rose == *at {
                m.move_to_ent(c, &g, 0.5);
                *going = true;
            }
            if *going && m.dist_sq_ent(&g) < 4.0 {
                fx.push(Fx::Golem { eid: g.eid, stop_nav: false, drop_rose: true });
                m.nav.clear();
            }
        }
        _ => {}
    }
}

fn set_squid_dir(m: &mut Mob, d: (f32, f32, f32)) {
    if let Extra::More(MoreExtra::Squid { dir, .. }) = &mut m.x {
        *dir = d;
    }
}

/// 좀벌레가 맞음 (vz.a(ow, float): 엔티티 피해 또는 마법이면 부르기 시작)
pub fn on_hurt(m: &mut Mob, entity_source: bool) {
    if m.kind != Kind::Silverfish || !entity_source {
        return;
    }
    for e in m.tasks.entries.iter_mut() {
        if let Task::More(MoreTask::SilverfishSummon { timer }) = &mut e.task {
            if *timer == 0 {
                *timer = 20;
            }
        }
    }
}

// ───────── 틱 끼움 ─────────

/// ps.bK 안 E() updateAITasks (작업·길 다음) — 박쥐
pub fn update_ai_tasks(m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) {
    if m.kind != Kind::Bat {
        return;
    }
    let (x, y, z) = (floor(m.b.pos.x), floor(m.b.pos.y), floor(m.b.pos.z));
    let Extra::More(MoreExtra::Bat { hanging, spot }) = &mut m.x else { return };
    let above_solid = super::blocks::table().info(c.block(x, y + 1, z)).normal;
    if *hanging {
        if !above_solid {
            *hanging = false;
            m.meta_dirty = true;
            fx.push(Fx::Effect { id: 1015, x, y, z });
        } else {
            if m.rng.next_int_n(200) == 0 {
                m.head_yaw = m.rng.next_int_n(360) as f32;
            }
            if c.closest_player(m.b.pos, 4.0).is_some() {
                if let Extra::More(MoreExtra::Bat { hanging, .. }) = &mut m.x {
                    *hanging = false;
                }
                m.meta_dirty = true;
                fx.push(Fx::Effect { id: 1015, x, y, z });
            }
        }
    } else {
        if let Some(s) = *spot {
            // adm.d(cj) isAirBlock, y < 1 이면 버림
            if c.block(s.0, s.1, s.2) >> 4 != 0 || s.1 < 1 {
                *spot = None;
            }
        }
        let near = spot.is_some_and(|s| {
            let (dx, dy, dz) = ((s.0 - m.b.pos.x as i32) as f64, (s.1 - m.b.pos.y as i32) as f64, (s.2 - m.b.pos.z as i32) as f64);
            dx * dx + dy * dy + dz * dz < 4.0
        });
        if spot.is_none() || m.rng.next_int_n(30) == 0 || near {
            let nx = m.b.pos.x as i32 + m.rng.next_int_n(7) - m.rng.next_int_n(7);
            let ny = m.b.pos.y as i32 + m.rng.next_int_n(6) - 2;
            let nz = m.b.pos.z as i32 + m.rng.next_int_n(7) - m.rng.next_int_n(7);
            if let Extra::More(MoreExtra::Bat { spot, .. }) = &mut m.x {
                *spot = Some((nx, ny, nz));
            }
        }
        let Extra::More(MoreExtra::Bat { spot: Some(s), .. }) = m.x else { return };
        let dx = s.0 as f64 + 0.5 - m.b.pos.x;
        let dy = s.1 as f64 + 0.1 - m.b.pos.y;
        let dz = s.2 as f64 + 0.5 - m.b.pos.z;
        m.b.vel.x += (dx.signum() * 0.5 - m.b.vel.x) * 0.1f32 as f64;
        m.b.vel.y += (dy.signum() * 0.7f32 as f64 - m.b.vel.y) * 0.1f32 as f64;
        m.b.vel.z += (dz.signum() * 0.5 - m.b.vel.z) * 0.1f32 as f64;
        let f = (m.b.vel.z.atan2(m.b.vel.x) * 180.0 / std::f64::consts::PI) as f32 - 90.0;
        let f1 = wrap180(f - m.yaw);
        m.move_forward = 0.5;
        m.yaw += f1;
        if m.rng.next_int_n(100) == 0 && above_solid {
            if let Extra::More(MoreExtra::Bat { hanging, .. }) = &mut m.x {
                *hanging = true;
            }
            m.meta_dirty = true;
        }
    }
}

/// pr.g moveEntityWithHeading 을 바꾸는 몹: 오징어 (tx.g: moveEntity(v) 만). true 면 기본 이동을 건너뛴다
pub fn custom_move(m: &mut Mob, c: &Ctx) -> bool {
    if m.kind == Kind::Squid {
        let v = m.b.vel;
        m.b.move_entity(c.w, v.x, v.y, v.z);
        return true;
    }
    false
}

/// 몹별 m() 끝부분 (onLivingUpdate 뒤)
pub fn post_living(m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) {
    match m.kind {
        Kind::Squid => squid_living(m, fx),
        Kind::Endermite => {
            if let Extra::More(MoreExtra::Endermite { lifetime, .. }) = &mut m.x {
                if !m.persistent {
                    *lifetime += 1;
                }
                if *lifetime >= 2400 {
                    m.removed = true;
                }
            }
        }
        Kind::IronGolem => {
            if let Extra::More(MoreExtra::Golem { attack, rose, .. }) = &mut m.x {
                if *attack > 0 {
                    *attack -= 1;
                }
                if *rose > 0 {
                    *rose -= 1;
                }
            }
            // ty.s(pk) collideWithEntity: 부딪힌 IMob (크리퍼 빼고) 을 1/20 로 대상
            let bb = m.b.bb.grow(0.2f32 as f64, 0.0, 0.2f32 as f64);
            for e in c.ents.iter() {
                if e.eid != m.eid && e.alive && e.kind.is_some_and(|k| k.imob() && k != Kind::Creeper) && bb.intersects(&e.bb) && m.rng.next_int_n(20) == 0 {
                    // ps.d(pr) setAttackTarget
                    m.attack_target = Some(e.eid);
                }
            }
        }
        Kind::SnowGolem => snow_golem(m, c, fx),
        _ => {}
    }
}

/// tx.m (서버 쪽)
fn squid_living(m: &mut Mob, fx: &mut Vec<Fx>) {
    let in_water = m.b.in_water;
    let Extra::More(MoreExtra::Squid { rot, rot_speed, push, spin, dir, pitch }) = &mut m.x else { return };
    *rot += *rot_speed;
    if *rot as f64 > std::f64::consts::PI * 2.0 {
        *rot = (*rot as f64 - std::f64::consts::PI * 2.0) as f32;
        if m.rng.next_int_n(10) == 0 {
            *rot_speed = 1.0 / (m.rng.next_float() + 1.0) * 0.2;
        }
        fx.push(Fx::Status { eid: m.eid, status: 19 });
    }
    if in_water {
        if *rot < std::f32::consts::PI {
            let f = *rot / std::f32::consts::PI;
            if f as f64 > 0.75 {
                *push = 1.0;
                *spin = 1.0;
            } else {
                *spin *= 0.8;
            }
        } else {
            *push *= 0.9;
            *spin *= 0.99;
        }
        m.b.vel.x = (dir.0 * *push) as f64;
        m.b.vel.y = (dir.1 * *push) as f64;
        m.b.vel.z = (dir.2 * *push) as f64;
        let h = (m.b.vel.x * m.b.vel.x + m.b.vel.z * m.b.vel.z).sqrt() as f32;
        m.body_yaw += (-(m.b.vel.x.atan2(m.b.vel.z) as f32) * 180.0 / std::f32::consts::PI - m.body_yaw) * 0.1;
        m.yaw = m.body_yaw;
        *pitch += (-((h as f64).atan2(m.b.vel.y) as f32) * 180.0 / std::f32::consts::PI - *pitch) * 0.1;
    } else {
        m.b.vel.x = 0.0;
        m.b.vel.y -= 0.08;
        m.b.vel.y *= 0.98f32 as f64;
        m.b.vel.z = 0.0;
        *pitch = (*pitch as f64 + (-90.0 - *pitch as f64) * 0.02) as f32;
    }
}

/// tw.m: 젖으면 1 (익사 출처), 더운 바이옴(온도 > 1)이면 1 (불), 발밑 네 귀퉁이에 눈 (온도 < 0.8)
fn snow_golem(m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) {
    let (x, y, z) = (floor(m.b.pos.x), floor(m.b.pos.y), floor(m.b.pos.z));
    let wet = m.b.in_water || c.raining && c.can_see_sky(x, y, z) || c.raining && c.can_see_sky(x, floor(m.b.pos.y + m.b.height as f64), z);
    if wet {
        super::living::attack_from(m, super::living::Source::Drown, 1.0, None, c.mob_loot, fx);
    }
    let temp = |bx: i32, by: i32, bz: i32| biome_temp(c, bx, by, bz);
    if temp(x, y, z) > 1.0 {
        super::living::attack_from(m, super::living::Source::OnFire, 1.0, None, c.mob_loot, fx);
    }
    for k in 0..4 {
        let bx = floor(m.b.pos.x + ((k % 2 * 2 - 1) as f32 * 0.25) as f64);
        let by = floor(m.b.pos.y);
        let bz = floor(m.b.pos.z + ((k / 2 % 2 * 2 - 1) as f32 * 0.25) as f64);
        // afi.aH (눈 덮개 78) canPlaceBlockAt: 아래가 불투명 꽉 찬 블록 (얼음·얼음 덩어리 빼고) 이거나 잎, 또는 다 쌓인 눈
        let below = c.block(bx, by - 1, bz);
        let ok = matches!(below >> 4, 18 | 161) || (below >> 4 == 78 && below & 15 == 7) || (super::blocks::table().info(below).normal && !matches!(below >> 4, 79 | 174));
        if c.block(bx, by, bz) >> 4 == 0 && temp(bx, by, bz) < 0.8 && ok {
            fx.push(Fx::SetBlock { x: bx, y: by, z: bz, state: 78 << 4, effect: false });
        }
    }
}

/// ady.a(cj) getFloatTemperature: 바이옴 온도, 높이 64 위로 갈수록 내려감 (정품 펄린 잡음 대신 (y−64)×0.05/30 의 평균값 — 미확인 차이)
fn biome_temp(c: &Ctx, x: i32, y: i32, z: i32) -> f32 {
    let b = c.w.chunks.get(&(x >> 4, z >> 4)).map(|ch| ch.biome(x & 15, z & 15)).unwrap_or(1);
    let base = match if b >= 128 { b - 128 } else { b } {
        0 | 7 | 24 => 0.5,
        1 => 0.8,
        2 | 17 | 8 | 35 | 36 | 37..=39 => 2.0,
        3 | 20 | 34 => 0.2,
        4 | 18 | 6 => if b == 6 { 0.8 } else { 0.7 },
        5 | 19 => 0.25,
        9 => 0.5,
        10 | 11 | 12 | 13 | 26 => 0.0,
        14 | 15 => 0.9,
        16 => 0.8,
        21..=23 => 0.95,
        25 => 0.2,
        27 | 28 => 0.6,
        29 => 0.7,
        30 | 31 => -0.5,
        32 | 33 => 0.3,
        _ => 0.5,
    };
    if y > 64 {
        base - (y - 64) as f32 * 0.05 / 30.0
    } else {
        base
    }
}

/// 박쥐 t_ 끝: 매달렸으면 멈추고 천장에 붙음, 아니면 vy × 0.6
pub fn after_tick(m: &mut Mob) {
    if let Extra::More(MoreExtra::Bat { hanging, .. }) = m.x {
        if hanging {
            m.b.vel = DVec3::ZERO;
            let y = m.b.pos.y.floor() + 1.0 - m.b.height as f64;
            let p = m.b.pos;
            m.b.set_position(p.x, y, p.z);
        } else {
            m.b.vel.y *= 0.6f32 as f64;
        }
    }
}

/// 박쥐가 맞으면 매달림 풂 (tk.a(ow, float))
pub fn on_hurt_any(m: &mut Mob) {
    if let Extra::More(MoreExtra::Bat { hanging, .. }) = &mut m.x {
        if *hanging {
            *hanging = false;
            m.meta_dirty = true;
        }
    }
}

// ───────── 떨굼·경험치 ─────────

fn drop(m: &Mob, fx: &mut Vec<Fx>, id: i16, damage: i16) {
    fx.push(Fx::Drop { x: m.b.pos.x, y: m.b.pos.y, z: m.b.pos.z, item: Item::new(id, 1, damage), vy_add: 0.0, vx_add: 0.0, vz_add: 0.0 });
}

/// 몹별 b(boolean, int) dropFewItems. 다룬 종류면 true
pub fn drop_few(m: &mut Mob, _hit: bool, looting: i32, fx: &mut Vec<Fx>) -> bool {
    match m.kind {
        Kind::Mooshroom => {
            let lr = |m: &mut Mob| m.rng.next_int_n(1 + looting);
            let j = m.rng.next_int_n(3) + lr(m);
            for _ in 0..j {
                drop(m, fx, 334, 0);
            }
            let j = m.rng.next_int_n(3) + 1 + lr(m);
            let burning = m.fire > 0;
            for _ in 0..j {
                drop(m, fx, if burning { 364 } else { 363 }, 0);
            }
        }
        Kind::Squid => {
            let j = m.rng.next_int_n(3 + looting) + 1;
            for _ in 0..j {
                drop(m, fx, 351, 0);
            }
        }
        Kind::IronGolem => {
            let j = m.rng.next_int_n(3);
            for _ in 0..j {
                drop(m, fx, 38, 0);
            }
            let j = 3 + m.rng.next_int_n(3);
            for _ in 0..j {
                drop(m, fx, 265, 0);
            }
        }
        Kind::SnowGolem => {
            let j = m.rng.next_int_n(16);
            for _ in 0..j {
                drop(m, fx, 332, 0);
            }
        }
        Kind::CaveSpider => return false,
        Kind::Silverfish | Kind::Endermite | Kind::Bat | Kind::Villager => {}
        _ => return false,
    }
    true
}

/// ps.b(wn) getExperiencePoints 의 바탕 (b_ experienceValue 또는 덮어쓴 값). None = 기존 규칙
pub fn xp_base(m: &Mob, world_rng: &mut JRand) -> Option<i32> {
    Some(match m.kind {
        Kind::Endermite => 3,
        Kind::Squid => 1 + world_rng.next_int_n(3),
        Kind::Bat | Kind::IronGolem | Kind::SnowGolem | Kind::Villager => 0,
        _ => return None,
    })
}

/// wi.r setProfession (wi.a(ok, pu) 가 세계 난수 rand(5) 로)
/// 주민 직업 (주민이 아니면 0)
pub fn profession(m: &Mob) -> i32 {
    match &m.x {
        Extra::More(MoreExtra::Villager { profession, .. }) => *profession,
        _ => 0,
    }
}

pub fn set_profession(m: &mut Mob, p: i32) {
    if let Extra::More(MoreExtra::Villager { profession, .. }) = &mut m.x {
        *profession = p;
    }
}

// ───────── 저장 ─────────

pub fn read_nbt(t: &Compound, m: &mut Mob) {
    match &mut m.x {
        Extra::More(MoreExtra::Bat { hanging, .. }) => *hanging = t.int("BatFlags") & 1 != 0,
        Extra::More(MoreExtra::Golem { player_created, .. }) => *player_created = t.boolean("PlayerCreated"),
        Extra::More(MoreExtra::Endermite { lifetime, player_spawned }) => {
            *lifetime = t.int("Lifetime") as i32;
            *player_spawned = t.boolean("PlayerSpawned");
        }
        Extra::More(MoreExtra::Villager { profession, age, trades, st }) => {
            *profession = t.int("Profession") as i32;
            *age = t.int("Age") as i32;
            crate::trade::read_nbt(t, trades);
            super::villager::read_nbt(t, st);
        }
        _ => {}
    }
}

pub fn write_nbt(m: &Mob, t: &mut Compound) {
    match &m.x {
        Extra::More(MoreExtra::Bat { hanging, .. }) => t.set("BatFlags", Tag::Byte(*hanging as i8)),
        Extra::More(MoreExtra::Golem { player_created, .. }) => {
            if m.kind == Kind::IronGolem {
                t.set("PlayerCreated", Tag::Byte(*player_created as i8));
            }
        }
        Extra::More(MoreExtra::Endermite { lifetime, player_spawned }) => {
            t.set("Lifetime", Tag::Int(*lifetime));
            t.set("PlayerSpawned", Tag::Byte(*player_spawned as i8));
        }
        Extra::More(MoreExtra::Villager { profession, age, trades, st }) => {
            t.set("Profession", Tag::Int(*profession));
            t.set("Age", Tag::Int(*age));
            if !t.has("ForcedAge") {
                t.set("ForcedAge", Tag::Int(0));
            }
            crate::trade::write_nbt(t, trades);
            super::villager::write_nbt(t, st);
        }
        _ => {}
    }
}

/// 메타데이터 (몹별 h())
pub fn write_meta(o: &mut Out, m: &Mob) {
    match &m.x {
        Extra::More(MoreExtra::Bat { hanging, .. }) => {
            o.u8(16).i8(*hanging as i8);
        }
        Extra::More(MoreExtra::Golem { player_created, .. }) => {
            if m.kind == Kind::IronGolem {
                o.u8(16).i8(*player_created as i8);
            }
        }
        Extra::More(MoreExtra::Villager { profession, age, .. }) => {
            o.u8(12).i8((*age).clamp(-1, 1) as i8);
            o.u8((2 << 5) | 16).i32(*profession);
        }
        _ => {}
    }
}

// ───────── 쓰기 (버섯소) ─────────

/// tr.a(wn): 그릇 → 버섯 수프, 가위 → 소 + 빨간 버섯 5. 처리했으면 true (아니면 소 to.a 로 — 우유·번식)
pub fn interact(srv: &mut Server, i: usize, target: i32, held: &Item) -> bool {
    let Some(mi) = srv.mobs.list.iter().position(|m| m.eid == target) else { return false };
    if srv.mobs.list[mi].kind != Kind::Mooshroom || srv.mobs.list[mi].child() {
        return false;
    }
    let creative = srv.players[i].creative();
    if held.id == 281 {
        let p = &mut srv.players[i];
        let h = p.inv.held;
        if held.count == 1 {
            p.inv.main[h] = Some(Item::new(282, 1, 0));
            srv.send_slot(i, 36 + h as i16);
            return true;
        }
        // wm.a(zx) addItemStackToInventory 가 되고 창작이 아니면 그릇 하나 덜기. 꽉 찼으면 아래로 (소)
        if p.inv.add(Item::new(282, 1, 0)).is_none() {
            if !creative {
                if let Some(it) = &mut p.inv.main[h] {
                    it.count -= 1;
                }
            }
            srv.send_inventory(i);
            return true;
        }
    }
    if held.id == 359 {
        let m = &mut srv.mobs.list[mi];
        m.removed = true;
        let (pos, yaw, pitch, h, health, body, name) = (m.b.pos, m.yaw, m.pitch, m.b.height, m.health, m.body_yaw, m.custom_name.clone());
        let mut cow = Mob::new(Kind::Cow, pos.x, pos.y, pos.z, srv.mobs.rng().next_long());
        cow.place(pos.x, pos.y, pos.z, yaw, pitch);
        cow.health = health;
        cow.body_yaw = body;
        cow.custom_name = name;
        super::add(srv, cow);
        for _ in 0..5 {
            crate::entity::spawn_item(srv, pos.x, pos.y + h as f64, pos.z, Item::new(40, 1, 0), false);
        }
        super::living::damage_held(srv, i, false);
        super::sound(srv, "mob.sheep.shear", pos.x, pos.y, pos.z, 1.0, 1.0);
        return true;
    }
    false
}

// ───────── 블록 연결 ─────────

/// 좀벌레 돌이 떨굼으로 부서짐 (ahz.a(adm, cj, alz, float, int) dropBlockAsItemWithChance): doTileDrops 면 좀벌레
pub fn on_block_dropped(srv: &mut Server, x: i32, y: i32, z: i32, state: u16, tool: Option<&Item>) {
    // 섬세한 손길이면 ahz.i 돌 아이템 (떨굼 표는 drops.rs 몫 — 섬세한 손길 자체가 아직 없음)
    if state >> 4 != 97 || !srv.level.rule_bool("doTileDrops") || crate::enchant::level(tool, 33) > 0 {
        return;
    }
    let mut m = Mob::new(Kind::Silverfish, x as f64 + 0.5, y as f64, z as f64 + 0.5, srv.mobs.rng().next_long());
    m.place(x as f64 + 0.5, y as f64, z as f64 + 0.5, 0.0, 0.0);
    super::add(srv, m);
}

/// 호박(86)/잭오랜턴(91) 놓임 (agv.c onBlockAdded → e trySpawnGolem): 눈 골렘 (^ # #) 먼저, 다음 철 골렘 (~^~ / ### / ~#~).
/// 정품 BlockPattern 은 6 방향 × 4 돌림을 다 보지만 (눕힌 골렘도 됨) 여기선 선 방향만 (팔은 x 축·z 축) — 정품과 다른 점.
/// 정품은 onInitialSpawn 을 안 부른다 → Mob::new 그대로
pub fn on_block_added(srv: &mut Server, x: i32, y: i32, z: i32, state: u16) {
    if !matches!(state >> 4, 86 | 91) {
        return;
    }
    let g = |srv: &Server, x: i32, y: i32, z: i32| srv.world.get(x, y, z) >> 4;
    let spawn = |srv: &mut Server, kind: Kind| {
        let (fx, fy, fz) = (x as f64 + 0.5, (y - 2) as f64 + 0.05, z as f64 + 0.5);
        let mut m = Mob::new(kind, fx, fy, fz, srv.mobs.rng().next_long());
        m.place(fx, fy, fz, 0.0, 0.0);
        if let Extra::More(MoreExtra::Golem { player_created, .. }) = &mut m.x {
            // ty.a(true) setPlayerCreated (눈 골렘은 깃발 없음)
            *player_created = kind == Kind::IronGolem;
        }
        m.meta_dirty = true;
        let ent = crate::v1122::advance::Ent::mob(&m);
        let (gx, gy, gz) = (m.b.pos.x, m.b.pos.y, m.b.pos.z);
        super::add(srv, m);
        for pi in 0..srv.players.len() {
            let p = &srv.players[pi];
            if (p.x - gx).abs() <= 5.0 && (p.y - gy).abs() <= 5.0 && (p.z - gz).abs() <= 5.0 {
                crate::v1122::advance::summoned(srv, pi, crate::v1122::advance::Ent { name: ent.name, pos: ent.pos });
            }
        }
    };
    if g(srv, x, y - 1, z) == 80 && g(srv, x, y - 2, z) == 80 {
        for (bx, by, bz) in [(x, y, z), (x, y - 1, z), (x, y - 2, z)] {
            crate::tick::set_block(srv, bx, by, bz, 0);
        }
        spawn(srv, Kind::SnowGolem);
        return;
    }
    let air = |srv: &Server, x: i32, y: i32, z: i32| srv.world.get(x, y, z) >> 4 == 0;
    if g(srv, x, y - 1, z) != 42 || g(srv, x, y - 2, z) != 42 {
        return;
    }
    for (ax, az) in [(1, 0), (0, 1)] {
        let arms = g(srv, x + ax, y - 1, z + az) == 42 && g(srv, x - ax, y - 1, z - az) == 42;
        let corners = air(srv, x + ax, y, z + az) && air(srv, x - ax, y, z - az) && air(srv, x + ax, y - 2, z + az) && air(srv, x - ax, y - 2, z - az);
        if arms && corners {
            for (bx, by, bz) in [(x, y, z), (x, y - 1, z), (x, y - 2, z), (x + ax, y - 1, z + az), (x - ax, y - 1, z - az)] {
                crate::tick::set_block(srv, bx, by, bz, 0);
            }
            spawn(srv, Kind::IronGolem);
            return;
        }
    }
}

/// 철 골렘 근접 (ty.r attackEntityAsMob): 피해 7 + rand(15), 맞으면 대상 vy += 0.4, 상태 4 + mob.irongolem.throw
pub fn golem_attack(m: &mut Mob) -> Option<(f32, f32)> {
    if m.kind != Kind::IronGolem {
        return None;
    }
    if let Extra::More(MoreExtra::Golem { attack, .. }) = &mut m.x {
        *attack = 10;
    }
    Some(((7 + m.rng.next_int_n(15)) as f32, 0.4))
}

/// 동굴 거미 독 (vm.r): 보통 7초, 어려움 15초, 독 0단계
pub fn cave_spider_poison(difficulty: u8) -> i32 {
    match difficulty {
        2 => 7,
        3 => 15,
        _ => 0,
    }
}

/// 스폰 자리 판정 덮어쓰기 (몹별 bR). None = 기존 규칙
pub fn can_spawn_here(m: &mut Mob, c: &Ctx) -> Option<bool> {
    let (x, y, z) = (floor(m.b.pos.x), floor(m.b.bb.min.y), floor(m.b.pos.z));
    Some(match m.kind {
        // tx.bR: 45 < y < 바다 높이 63
        Kind::Squid => m.b.pos.y > 45.0 && m.b.pos.y < 63.0,
        Kind::Bat => {
            if y >= 63 {
                return Some(false);
            }
            let l = c.light(x, y, z);
            // tk.a(Calendar): 10/20~11/3 이면 7, 아니면 반은 거절하고 4
            let bound = if halloween() {
                7
            } else if m.rng.next_bool() {
                return Some(false);
            } else {
                4
            };
            l <= m.rng.next_int_n(bound)
        }
        // vz/vp.bR: vv.bR 다음 5칸 안에 플레이어가 없어야
        Kind::Silverfish | Kind::Endermite => {
            let base = c.difficulty != 0 && {
                if c.sky_light(x, y, z) > m.rng.next_int_n(32) {
                    false
                } else {
                    c.light(x, y, z) <= m.rng.next_int_n(8)
                }
            } && m.path_weight(c, x, y, z) >= 0.0;
            base && c.closest_player(m.b.pos, 5.0).is_none()
        }
        _ => return None,
    })
}

/// 동물 스폰 블록 (tm.bn): 버섯소는 균사체
pub fn spawn_block(k: Kind) -> u16 {
    if k == Kind::Mooshroom {
        110
    } else {
        2
    }
}


/// tz.K (물 몹): 숨은 물 밖에서 줄고 (−20 이면 익사 2), 물 안이면 300. tx.V() isInWater 는 상자를 위아래 0.6 줄여 물 흐름을 한 번 더 받는다.
/// pr.K 의 눈-물 숨 (aY canBreatheUnderwater = true) 은 건너뛴다. 다룬 종류면 true
pub fn water_mob_air(m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) -> bool {
    if m.kind != Kind::Squid {
        return false;
    }
    let bb = m.b.bb.grow(0.0, -0.6f32 as f64, 0.0);
    let (wet, push) = super::phys::material_push(c.w, &bb, super::blocks::MAT_WATER, true);
    if let Some(v) = push {
        m.b.vel.x += v.x * 0.014;
        m.b.vel.y += v.y * 0.014;
        m.b.vel.z += v.z * 0.014;
    }
    let before = m.air;
    if m.alive() && !wet {
        m.air -= 1;
        if m.air == -20 {
            m.air = 0;
            super::living::attack_from(m, super::living::Source::Drown, 2.0, None, c.mob_loot, fx);
        }
    } else {
        m.air = 300;
    }
    if before != m.air {
        m.meta_dirty = true;
    }
    true
}

/// 낙하 피해가 없는 몹 (tk/tq e(float, float) 빈 덮어쓰기)
pub fn no_fall(k: Kind) -> bool {
    matches!(k, Kind::Bat | Kind::IronGolem | Kind::SnowGolem)
}

/// tk.a(Calendar): 오늘이 10/20~11/3 인지 (정품 Calendar 는 컴퓨터 지역 시간 — 여기선 UTC 날짜, 하루 경계가 9 시간 다를 수 있음)
pub fn halloween() -> bool {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let (m, d) = month_day(secs.div_euclid(86400));
    m == 10 && d >= 20 || m == 11 && d <= 3
}

/// 1970-01-01 부터 날 수 → (월, 일) (H. Hinnant civil_from_days)
fn month_day(z: i64) -> (u32, u32) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (m, d)
}

#[cfg(test)]
#[test]
fn month_day_known() {
    assert_eq!(month_day(0), (1, 1));
    // 2026-10-26 = 20752 일
    assert_eq!(month_day(20752), (10, 26));
    assert_eq!(month_day(20759), (11, 2));
}

// ───────── 늑대 길들이기 (ua / qa EntityTameable / se 앉기 / rb 주인 따라가기 / sr·ss 주인 지키기 / qt 구걸) ─────────

/// 플레이어 쪽 기억 (pr.bd/be revenge, pr.bf/bg lastAttacker). 플레이어 구조체는 다른 레인 것이라 여기 둔다
#[derive(Clone, Debug, Default)]
pub struct PInfo {
    pub eid: i32,
    pub uuid: u128,
    pub spectator: bool,
    /// (때린 쪽, 그때 틱)
    pub revenge: Option<(i32, u64)>,
    pub hit: Option<(i32, u64)>,
}

thread_local! {
    static PLAYERS: std::cell::RefCell<Vec<PInfo>> = const { std::cell::RefCell::new(Vec::new()) };
    static MEMO: std::cell::RefCell<std::collections::HashMap<i32, (Option<(i32, u64)>, Option<(i32, u64)>)>> = std::cell::RefCell::new(std::collections::HashMap::new());
}

/// 몹 틱 앞: 플레이어 표 만들기
pub fn snapshot_players(srv: &Server) {
    let tick = srv.tick;
    let v: Vec<PInfo> = MEMO.with(|mm| {
        let mm = mm.borrow();
        srv.players
            .iter()
            .filter(|p| p.joined)
            .map(|p| {
                let (r, h) = mm.get(&p.eid).cloned().unwrap_or((None, None));
                // pr.t_ (onEntityUpdate): revenge 는 100 틱 지나면 (또는 때린 쪽이 죽으면) 잊는다. 지금보다 뒤 틱 = 다른 세계의 찌꺼기
                let alive = |e: i32| srv.mobs.list.iter().any(|m| m.eid == e && m.alive()) || srv.players.iter().any(|q| q.eid == e && !q.dead);
                let r = r.filter(|&(e, t)| t <= tick && tick - t <= 100 && alive(e));
                let h = h.filter(|&(_, t)| t <= tick);
                PInfo { eid: p.eid, uuid: p.uuid, spectator: p.mode == 3, revenge: r, hit: h }
            })
            .collect()
    });
    PLAYERS.with(|p| *p.borrow_mut() = v);
}

/// pr.b(pr) setRevengeTarget — 플레이어가 몹·화살에 맞았다
pub fn note_player_hurt(player: i32, by: Option<i32>, tick: u64) {
    if let Some(b) = by {
        if b != player {
            MEMO.with(|m| m.borrow_mut().entry(player).or_default().0 = Some((b, tick)));
        }
    }
}

/// pr.p(pk) setLastAttacker — 플레이어가 때렸다 (wn.f)
pub fn note_player_hit(player: i32, target: i32, tick: u64) {
    MEMO.with(|m| m.borrow_mut().entry(player).or_default().1 = Some((target, tick)));
}

pub fn forget_player(eid: i32) {
    MEMO.with(|m| m.borrow_mut().remove(&eid));
}

/// ---- sp1165b ---- 1.16 고양이 앉기(catgift)도 같은 주인 정보를 씀
pub(super) fn owner_info_pub(m: &Mob) -> Option<PInfo> {
    owner_info(m)
}

fn owner_info(m: &Mob) -> Option<PInfo> {
    let Extra::Animal(a) = &m.x else { return None };
    let o = a.owner?;
    PLAYERS.with(|p| p.borrow().iter().find(|p| p.uuid == o).cloned())
}

pub fn tamed(m: &Mob) -> bool {
    matches!(&m.x, Extra::Animal(a) if m.kind == Kind::Wolf && a.tamed)
}

fn sitting(m: &Mob) -> bool {
    matches!(&m.x, Extra::Animal(a) if a.sitting)
}

fn set_sitting(m: &mut Mob, s: bool) {
    if let Extra::Animal(a) = &mut m.x {
        if a.sitting != s {
            a.sitting = s;
            m.meta_dirty = true;
        }
    }
}

/// se.a(boolean) — 앉기 작업의 명령 깃발
fn set_sit_order(m: &mut Mob, s: bool) {
    for e in m.tasks.entries.iter_mut() {
        if let Task::More(MoreTask::Sit { order }) = &mut e.task {
            *order = s;
        }
    }
}

/// ua.d(zx) isBreedingItem: 늑대가 좋아하는 고기 (zs.g) — 날/익힌 돼지·소·닭, 썩은 살
pub fn wolf_food(id: i16) -> Option<i32> {
    // zs.h(zx) getHealAmount
    Some(match id {
        319 | 363 => 3,
        320 | 364 => 8,
        365 => 2,
        366 => 6,
        367 => 4,
        _ => return None,
    })
}

/// UUID → "xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx"
pub fn uuid_str(u: u128) -> String {
    let h = format!("{u:032x}");
    format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
}

pub fn parse_uuid(s: &str) -> Option<u128> {
    let h: String = s.chars().filter(|c| *c != '-').collect();
    if h.len() != 32 {
        return None;
    }
    u128::from_str_radix(&h, 16).ok()
}

/// ua.a(pr, pr) shouldAttackEntity: 크리퍼·가스트 안 됨, 같은 주인 늑대 안 됨 (플레이어끼리는 PvP 켜짐으로 봄)
fn should_attack(t: &super::Ent, owner: u128) -> bool {
    if matches!(t.kind, Some(Kind::Creeper)) {
        return false;
    }
    !(t.kind == Some(Kind::Wolf) && t.tame.is_some_and(|(o, _)| o == owner))
}

/// 늑대 작업 목록 (ua 생성자 순서 그대로)
pub fn wolf_tasks(m: &mut Mob) {
    let t = &mut m.tasks;
    let g = &mut m.targets;
    t.add(1, Task::Swim);
    t.add(2, Task::More(MoreTask::Sit { order: false }));
    t.add(3, Task::Leap { vy: 0.4, target: None });
    t.add(4, Task::Melee { speed: 1.0, long_memory: true, only: None, delay: 0, cooldown: 0, last: DVec3::ZERO, spider: false, checked: 0, ticks: 0 });
    t.add(5, Task::More(MoreTask::FollowOwner { speed: 1.0, min: 10.0, max: 2.0, timer: 0, saved_avoid: true, owner: None }));
    t.add(6, Task::Mate { speed: 1.0, partner: None, delay: 0 });
    t.add(7, Task::Wander { speed: 1.0, chance: 120, t: DVec3::ZERO, must: false });
    t.add(8, Task::More(MoreTask::Beg { range: 8.0, player: None, timer: 0 }));
    t.add(9, Task::Watch { range: 8.0, chance: 0.02, target: None, time: 0 });
    t.add(9, Task::LookIdle { dx: 0.0, dz: 0.0, time: 0 });
    g.add(1, Task::More(MoreTask::OwnerHurtBy { seen: 0, pending: None, t: ai::TargetBase { check_sight: false, unseen: 0 } }));
    g.add(2, Task::More(MoreTask::OwnerHurt { seen: 0, pending: None, t: ai::TargetBase { check_sight: false, unseen: 0 } }));
    g.add(3, Task::HurtBy { call_help: true, seq: 0, t: ai::TargetBase { check_sight: false, unseen: 0 } });
    // sq(tm, false, tv || tu): 길들지 않았을 때만 양·토끼
    g.add(4, Task::Nearest { chance: 10, check_sight: false, spider: false, sheep: true, filter: None, found: None, t: ai::TargetBase { check_sight: false, unseen: 0 } });
    g.add(5, Task::Nearest { chance: 10, check_sight: false, spider: false, sheep: false, filter: Some(|e| e.kind == Some(Kind::Skeleton)), found: None, t: ai::TargetBase { check_sight: false, unseen: 0 } });
    m.nav.flags.avoid_water = true;
}

fn owner_ent<'a>(m: &Mob, c: &'a Ctx) -> Option<(&'a super::Ent, PInfo)> {
    let info = owner_info(m)?;
    c.ent(info.eid).filter(|e| e.alive).map(|e| (e, info))
}

pub(super) fn wolf_should(t: &mut MoreTask, m: &mut Mob, c: &Ctx) -> Option<bool> {
    Some(match t {
        MoreTask::Sit { order } => {
            if !tamed(m) || m.b.in_water || !m.b.on_ground {
                return Some(false);
            }
            match owner_info(m) {
                None => true,
                Some(o) => {
                    let near = c.ent(o.eid).is_some_and(|e| m.dist_sq_ent(e) < 144.0);
                    if near && o.revenge.is_some() {
                        false
                    } else {
                        *order
                    }
                }
            }
        }
        MoreTask::FollowOwner { min, owner, .. } => {
            let Some((e, info)) = owner_ent(m, c) else { return Some(false) };
            if info.spectator || sitting(m) || m.dist_sq_ent(e) < (*min * *min) as f64 {
                return Some(false);
            }
            *owner = Some(e.eid);
            true
        }
        MoreTask::Beg { range, player, .. } => {
            let Some(p) = c.closest_player(m.b.pos, *range as f64) else { return Some(false) };
            let (eid, held) = (p.eid, p.held);
            *player = Some(eid);
            begs_for(m, held)
        }
        MoreTask::OwnerHurtBy { .. } | MoreTask::OwnerHurt { .. } => {
            if !tamed(m) {
                return Some(false);
            }
            let Some(info) = owner_info(m) else { return Some(false) };
            let by = matches!(t, MoreTask::OwnerHurtBy { .. });
            let (MoreTask::OwnerHurtBy { seen, pending, .. } | MoreTask::OwnerHurt { seen, pending, .. }) = t else { unreachable!() };
            let pick = if by { info.revenge } else { info.hit };
            let Some((target, at)) = pick else { return Some(false) };
            let Some(e) = c.ent(target).cloned() else { return Some(false) };
            if at == *seen || !ai::suitable(m, c, &e, false, false) || !should_attack(&e, info.uuid) {
                return Some(false);
            }
            *pending = Some((target, at));
            true
        }
        // sl.a(): 마을 없으면 false. b = 가까운 공격자; 크리퍼면 false; 알맞으면 true, 아니면 1/20 로 가까운 미움받는 플레이어
        MoreTask::DefendVillage { pick, .. } => {
            let Extra::More(MoreExtra::Golem { village: Some(v), .. }) = &m.x else { return Some(false) };
            let Some((aggr, bad)) = super::villager::defend_info(*v) else { return Some(false) };
            let nearest = |ids: &[i32], m: &Mob| {
                let mut best = f64::MAX;
                let mut out = None;
                for &e in ids {
                    if let Some(en) = c.ent(e) {
                        let d = m.dist_sq_ent(en);
                        if !(d > best) {
                            best = d;
                            out = Some(en.clone());
                        }
                    }
                }
                out
            };
            let b = nearest(&aggr, m);
            if b.as_ref().is_some_and(|e| e.kind == Some(Kind::Creeper)) {
                return Some(false);
            }
            if let Some(e) = b.as_ref().filter(|e| defend_suitable(m, c, e)) {
                *pick = Some(e.eid);
                return Some(true);
            }
            if m.rng.next_int_n(20) == 0 {
                let p = nearest(&bad, m);
                let ok = p.as_ref().is_some_and(|e| defend_suitable(m, c, e));
                *pick = p.filter(|_| ok).map(|e| e.eid);
                ok
            } else {
                false
            }
        }
        _ => return None,
    })
}

/// si.a(): 살아 있고, 물 밖, 땅 위, 속도 안 바뀜, 거래 상대가 4칸 안 (거래 창은 customer_of 가 보장)
fn trade_stop_should(m: &Mob, c: &Ctx) -> bool {
    if !m.alive() || m.b.in_water || !m.b.on_ground || m.track.velocity_changed {
        return false;
    }
    let Some(p) = crate::container::customer_of(m.eid).and_then(|e| c.ent(e)) else { return false };
    m.dist_sq_ent(p) <= 16.0
}

/// st.a(pr, false) (집 안 검사 포함). 미확인: nearbyOnly 의 길 찾기 검사(st.a(pr))는 다른 대상 작업처럼 생략
fn defend_suitable(m: &mut Mob, c: &Ctx, e: &super::Ent) -> bool {
    // ty.a(Class) canAttackClass: 플레이어가 만든 철 골렘은 플레이어를 공격하지 않는다
    if e.player && matches!(m.x, Extra::More(MoreExtra::Golem { player_created: true, .. })) {
        return false;
    }
    ai::suitable(m, c, e, false, false)
}

/// qt.a(wn): 길들지 않았는데 뼈, 또는 좋아하는 고기
fn begs_for(m: &Mob, held: Option<i16>) -> bool {
    match held {
        Some(352) if !tamed(m) => true,
        Some(id) => wolf_food(id).is_some(),
        None => false,
    }
}

pub(super) fn wolf_cont(t: &mut MoreTask, m: &mut Mob, c: &Ctx) -> Option<bool> {
    Some(match t {
        MoreTask::Sit { .. } => return wolf_should(t, m, c),
        MoreTask::FollowOwner { max, owner, .. } => {
            let Some(e) = owner.and_then(|o| c.ent(o)) else { return Some(false) };
            !m.nav.no_path() && m.dist_sq_ent(e) > (*max * *max) as f64 && !sitting(m)
        }
        MoreTask::Beg { range, player, timer } => {
            let Some(p) = player.and_then(|p| c.ent(p)).filter(|p| p.alive) else { return Some(false) };
            if m.dist_sq_ent(p) > (*range * *range) as f64 {
                false
            } else {
                *timer > 0 && begs_for(m, p.held)
            }
        }
        MoreTask::OwnerHurtBy { t, .. } | MoreTask::OwnerHurt { t, .. } | MoreTask::DefendVillage { t, .. } => ai::target_cont(m, c, t),
        _ => return None,
    })
}

pub(super) fn wolf_start(t: &mut MoreTask, m: &mut Mob) -> bool {
    match t {
        MoreTask::Sit { .. } => {
            m.nav.clear();
            set_sitting(m, true);
        }
        MoreTask::FollowOwner { timer, saved_avoid, .. } => {
            *timer = 0;
            *saved_avoid = m.nav.flags.avoid_water;
            m.nav.flags.avoid_water = false;
        }
        MoreTask::Beg { timer, .. } => {
            if let Extra::Animal(a) = &mut m.x {
                a.begging = true;
            }
            m.meta_dirty = true;
            *timer = 40 + m.rng.next_int_n(40);
        }
        MoreTask::OwnerHurtBy { seen, pending, t } | MoreTask::OwnerHurt { seen, pending, t } => {
            if let Some((target, at)) = pending.take() {
                m.attack_target = Some(target);
                *seen = at;
            }
            t.unseen = 0;
        }
        // sl.c(): this.a.d(b) setAttackTarget → st.c()
        MoreTask::DefendVillage { pick, t } => {
            m.attack_target = pick.take();
            t.unseen = 0;
        }
        _ => return false,
    }
    true
}

pub(super) fn wolf_reset(t: &mut MoreTask, m: &mut Mob) -> bool {
    match t {
        MoreTask::Sit { .. } => set_sitting(m, false),
        MoreTask::FollowOwner { owner, .. } => {
            *owner = None;
            m.nav.clear();
            m.nav.flags.avoid_water = true;
        }
        MoreTask::Beg { player, .. } => {
            if let Extra::Animal(a) = &mut m.x {
                a.begging = false;
            }
            m.meta_dirty = true;
            *player = None;
        }
        MoreTask::OwnerHurtBy { .. } | MoreTask::OwnerHurt { .. } | MoreTask::DefendVillage { .. } => m.attack_target = None,
        _ => return false,
    }
    true
}

pub(super) fn wolf_update(t: &mut MoreTask, m: &mut Mob, c: &Ctx) -> bool {
    match t {
        MoreTask::FollowOwner { speed, timer, owner, .. } => {
            let Some(e) = owner.and_then(|o| c.ent(o)).cloned() else { return true };
            let fs = m.face_speed();
            m.look_at(&e, 10.0, fs);
            if sitting(m) {
                return true;
            }
            *timer -= 1;
            if *timer > 0 {
                return true;
            }
            *timer = 10;
            if m.move_to_ent(c, &e, *speed) || m.dist_sq_ent(&e) < 144.0 {
                return true;
            }
            // 12 칸 넘게 떨어졌는데 길이 없으면 주인 둘레 5×5 테두리의 설 자리로 순간이동
            let (x, z, y) = (floor(e.pos.x) - 2, floor(e.pos.z) - 2, floor(e.bb.min.y));
            let pass = |bx: i32, by: i32, bz: i32| {
                let s = c.block(bx, by, bz);
                s >> 4 == 0 || !super::blocks::table().info(s).full
            };
            for l in 0..=4 {
                for i1 in 0..=4 {
                    if (l < 1 || i1 < 1 || l > 3 || i1 > 3) && super::spawn::solid_top(c, x + l, y - 1, z + i1) && pass(x + l, y, z + i1) && pass(x + l, y + 1, z + i1) {
                        let (yaw, pitch) = (m.yaw, m.pitch);
                        m.place((x + l) as f64 + 0.5, y as f64, (z + i1) as f64 + 0.5, yaw, pitch);
                        m.nav.clear();
                        return true;
                    }
                }
            }
        }
        MoreTask::Beg { player, timer, .. } => {
            if let Some(p) = player.and_then(|p| c.ent(p)).cloned() {
                let fs = m.face_speed();
                m.look_at(&p, 10.0, fs);
            }
            *timer -= 1;
        }
        MoreTask::Sit { .. } | MoreTask::OwnerHurtBy { .. } | MoreTask::OwnerHurt { .. } => {}
        _ => return false,
    }
    true
}

/// ua.a(ow, float): 앉기 풀고, 플레이어·화살이 아닌 엔티티 피해는 (피해 + 1) / 2
pub fn wolf_hurt(m: &mut Mob, entity_not_player_arrow: bool, amount: f32) -> f32 {
    if m.kind != Kind::Wolf {
        return amount;
    }
    set_sit_order(m, false);
    if entity_not_player_arrow {
        (amount + 1.0) / 2.0
    } else {
        amount
    }
}

/// ua.m 끝 + ua.d(pr): 대상이 없으면 화 풀림, 길들지 않았는데 대상이 생기면 화남
pub fn wolf_living(m: &mut Mob) {
    if m.kind != Kind::Wolf {
        return;
    }
    let t = tamed(m);
    let has = m.attack_target.is_some();
    if let Extra::Animal(a) = &mut m.x {
        let want = if has { a.angry || !t } else { false };
        if want != a.angry {
            a.angry = want;
            m.meta_dirty = true;
        }
    }
}

/// qa.m(boolean) setTamed + ua.m: 최대 체력 20 (아니면 8)
fn set_tamed(m: &mut Mob, owner: u128) {
    if let Extra::Animal(a) = &mut m.x {
        a.tamed = true;
        a.owner = Some(owner);
    }
    // ---- isrv12b ---- m.x tame_animal (qa 길들이기 성공)
    if crate::v1122::blocks::on() {
        crate::v1122::advance::queue(crate::v1122::advance::Who::Uuid(owner), crate::v1122::advance::Ev::Tamed(crate::v1122::advance::Ent::mob(m)));
    }
    m.attrs.max_health = 20.0;
    m.meta_dirty = true;
}

/// 읽기 (qa.a(dn)): OwnerUUID (또는 옛 Owner 이름 — 이름→UUID 변환은 없음) 이 있으면 길듦
pub fn wolf_loaded(m: &mut Mob, owner: Option<u128>, sit: bool) {
    if let Some(o) = owner {
        set_tamed(m, o);
    }
    set_sit_order(m, sit);
    set_sitting(m, sit);
}

/// ua.b(ph) createChild: 부모가 길들었으면 아기도 같은 주인
pub fn wolf_child(parent: &Mob, baby: &mut Mob) {
    if parent.kind != Kind::Wolf {
        return;
    }
    if let Extra::Animal(a) = &parent.x {
        if let Some(o) = a.owner {
            set_tamed(baby, o);
        }
    }
}

/// ua.a(tm) canMateWith: 둘 다 길들고, 짝이 앉아 있지 않아야
pub fn can_mate(m: &Mob, e: &super::Ent) -> bool {
    if m.kind != Kind::Wolf {
        return true;
    }
    tamed(m) && e.tame.is_some_and(|(_, sit)| !sit)
}

/// ua.C canDespawn: 길들지 않았고 2400 틱 넘음
pub fn wolf_can_despawn(m: &Mob) -> bool {
    m.kind == Kind::Wolf && !tamed(m) && m.ticks > 2400
}

/// ua.a(wn) interact. 처리했으면 true (아니면 tm.a 로 — 번식)
pub fn wolf_interact(srv: &mut Server, i: usize, target: i32) -> bool {
    let Some(mi) = srv.mobs.list.iter().position(|m| m.eid == target && m.kind == Kind::Wolf) else { return false };
    let creative = srv.players[i].creative();
    let held = srv.players[i].inv.held_item().cloned();
    let puuid = srv.players[i].uuid;
    let h = srv.players[i].inv.held;
    let consume = |srv: &mut Server| {
        if !creative {
            let p = &mut srv.players[i];
            if let Some(it) = &mut p.inv.main[h] {
                it.count -= 1;
                if it.count <= 0 {
                    p.inv.main[h] = None;
                }
            }
            srv.send_slot(i, 36 + h as i16);
        }
    };
    let m = &mut srv.mobs.list[mi];
    let (is_tamed, angry, owner) = match &m.x {
        Extra::Animal(a) => (a.tamed, a.angry, a.owner),
        _ => return false,
    };
    if is_tamed {
        if let Some(it) = &held {
            if let Some(heal) = wolf_food(it.id) {
                if m.health < 20.0 {
                    m.health = (m.health + heal as f32).min(m.attrs.max_health as f32);
                    m.meta_dirty = true;
                    consume(srv);
                    return true;
                }
            } else if it.id == 351 {
                let col = (15 - (it.damage & 15)) as u8;
                if let Extra::Animal(a) = &mut m.x {
                    if a.color != col {
                        a.color = col;
                        m.meta_dirty = true;
                        consume(srv);
                        return true;
                    }
                }
            }
        }
        let breeding = held.as_ref().is_some_and(|it| wolf_food(it.id).is_some());
        if owner == Some(puuid) && !breeding {
            let s = !sitting(m);
            set_sit_order(m, s);
            m.jumping = false;
            m.nav.clear();
            m.attack_target = None;
            return true;
        }
        return false;
    }
    if held.as_ref().is_some_and(|it| it.id == 352) && !angry {
        consume(srv);
        let m = &mut srv.mobs.list[mi];
        let eid = m.eid;
        let ok = m.rng.next_int_n(3) == 0;
        if ok {
            set_tamed(m, puuid);
            m.nav.clear();
            m.attack_target = None;
            if let Extra::Animal(a) = &mut m.x {
                a.angry = false;
            }
            set_sit_order(m, true);
            m.health = 20.0;
        }
        // l(bool) 하트/연기 조각 7 개는 클라 몫 (상태 7 / 6)
        let mut o = Out::id(0x1A);
        o.i32(eid).i8(if ok { 7 } else { 6 });
        crate::mob::broadcast_near(srv, srv.mobs.list[mi].b.pos.x, srv.mobs.list[mi].b.pos.z, &o);
        return true;
    }
    false
}
