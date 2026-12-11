//! 몹 (rs-mobs 레인). 정품 대조 클래스·정품과 다른 점은 docs/lanes/rs-mobs.md.
//!
//! 흐름 (서버 틱마다 `tick(srv)`):
//! 1. 새로 불러온 청크의 `Entities` 에서 아는 몹을 꺼내 목록에 넣는다 (store.rs). 모르는 엔티티는 그대로 남긴다.
//! 2. 자연 스폰 / 스포너 블록 / 새 청크 동물 (spawn.rs)
//! 3. 몹마다: onEntityUpdate(물·불·숨·무적틱·죽음) → onLivingUpdate(AI 작업 → 길 → 이동/시선/점프 도우미 → 물리) (living.rs, ai.rs)
//! 4. 결과(때리기·폭발·떨굼·소리·새끼)를 세계에 적용 (apply)
//! 5. 추적: 범위 안 플레이어에게 S0F 스폰, S15~S18 이동, S19 머리, S12 속도, S1C 메타데이터, S13 지우기 (track.rs)
//! 저장 직전 `store_all` 이 몹을 자기 청크 `Entities` 에 다시 써 넣는다.

pub mod ai;
pub mod cure;
pub mod enderman;
pub mod loot;
pub mod effects;
pub mod blocks;
pub mod explode;
pub mod kinds;
pub mod living;
pub mod m12;
/// ---- mob1165 ---- 1.16.5 서버 모드 1.13~1.16 몹
pub mod m16;
/// ---- raid1165 ---- 1.16 벌 행동 · 벌집 블록 엔티티 · 관심 지점 · 습격
pub mod bee;
pub mod hive;
pub mod poi;
pub mod raid;
pub mod turtle;
// ---- rest165 ---- 드라운드 bde.b 바닷가로
pub mod beach;
// ---- sp1165 ----
pub mod panda;
pub mod fox;
pub mod catgift;
pub mod dolphin;
pub mod trader_spawn;
#[cfg(test)]
mod m16_tests;
#[cfg(test)]
mod ai165_tests;
#[cfg(test)]
mod rest165_tests;
#[cfg(test)]
mod rest165_fp_tests;
#[cfg(test)]
mod raid_tests;
pub mod more;
pub mod villager;
pub mod more2;
pub mod nether;
pub mod path;
pub mod swimnav; // ---- ai165 ----
pub mod water_nav;
pub mod pig;
pub mod phys;
pub mod rand;
pub mod resist;
pub mod spawn;
pub mod store;
pub mod track;
pub mod guardian;
pub mod wither;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_more;
#[cfg(test)]
#[path = "ai_list_tests.rs"]
mod ai_list_tests;
#[cfg(test)]
#[path = "more2_tests.rs"]
mod more2_tests;
#[cfg(test)]
#[path = "boss_tests.rs"]
mod boss_tests;
#[cfg(test)]
#[path = "cure_tests.rs"]
mod cure_tests;
#[cfg(test)]
#[path = "villager_tests.rs"]
mod villager_tests;
#[cfg(test)]
#[path = "mobcmp_tests.rs"]
mod mobcmp_tests;

pub use kinds::Kind;

use crate::nbt::Compound;
use crate::proto::{Item, Out};
use crate::server::Server;
use crate::world::World;
use phys::{Aabb, Body, DVec3};
use rand::JRand;
use std::collections::HashSet;

/// 좀비 갈래. 1.8.9 는 Plain·Villager(we.m isVillager), 1.12 는 Husk(adb — 1.12.2 서버에서만)가 더 있다.
/// 저장은 1.8.9 꼴 IsVillager · 1.10 꼴 ZombieType 6 (mob/store.rs), 메타 13 = 0/1/2 (mob/track.rs)
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ZombieKind {
    #[default]
    Plain,
    Villager,
    Husk,
}

/// 스켈레톤 갈래 (1.8.9 wa SkeletonType 0·1, 1.12 스트레이 ado 는 1.10 꼴 2 — 1.12.2 서버에서만)
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SkeletonKind {
    #[default]
    Normal,
    Wither,
    Stray,
}

impl SkeletonKind {
    /// 저장·메타 번호 (SkeletonType · 메타 13)
    pub fn id(self) -> i8 {
        match self {
            SkeletonKind::Normal => 0,
            SkeletonKind::Wither => 1,
            SkeletonKind::Stray => 2,
        }
    }
}

impl ZombieKind {
    /// 메타 13 번호 (0 좀비 · 1 주민 · 2 허스크)
    pub fn id(self) -> i8 {
        match self {
            ZombieKind::Plain => 0,
            ZombieKind::Villager => 1,
            ZombieKind::Husk => 2,
        }
    }
}

/// 몹 종류별 상태
#[derive(Clone, Debug)]
pub enum Extra {
    None,
    /// profession: 1.12 좀비 주민 직업 (adu 메타 16 · NBT Profession, 0..5). 1.8.9 서버에서는 늘 0 (쓰지 않음)
    Zombie { child: bool, kind: ZombieKind, profession: i32 },
    Skeleton { kind: SkeletonKind, attack_time: i32, seen_ticks: i32 },
    Creeper { state: i8, ignited: bool, powered: bool, since_ignited: i32, last_since: i32, fuse: i32, radius: i32 },
    Spider,
    Slime { size: i32, jump_delay: i32, squish: f32, was_on_ground: bool },
    /// bm = vo.bm (쳐다보거나 맞아서 화남 — 그동안은 1/100 로 소리 안 멈춤), tp = 피해 뒤 순간이동 차례 (vo.a(ow,float) 의 n(), 부르는 쪽이 Ctx 로)
    Enderman { carried: u16, screaming: bool, bm: bool, tp: bool },
    Animal(Animal),
    /// rs-arrow 레인 새 몹 (more.rs)
    More(more::MoreExtra),
    /// rs-dim 레인 네더 몹 (nether.rs)
    Nether(nether::NExtra),
    /// rs-boss 레인: 가디언·엘더 (guardian.rs), 위더 (wither.rs)
    Guardian(guardian::Guardian),
    Wither(wither::Wither),
    // ---- mods v5 5단계 ---- 모드 몹 (번호·정의·모드 바이트·쌓인 훅 사건)
    V5(Box<crate::v5::ent::V5Mob>),
    /// ---- isrv12b ---- 1.12.2 몹 (셜커·습격자·벡스 — m12.rs). 북극곰·라마·앵무새는 Animal(+m12)
    M12(m12::M12),
    /// ---- mob1165 ---- 1.16.5 몹 (Animal 이 아닌 것 — 물고기·돌고래·드라운드·팬텀·약탈자 …). 동물은 Animal(+m16)
    M16(Box<m16::State>),
}

/// 아기 좀비가 탈 닭 (we.a(ok, pu))
pub enum PendingMount {
    /// aR().b(5, 3, 5) 안 po.b (살아 있고 아무도 안 탄·아무것도 안 탄) 닭 중 첫째
    Nearby,
    /// new tn: 좀비 자리·방향, onInitialSpawn(무리 자료 없음) 을 마친 닭
    New(Box<Mob>),
}

#[derive(Clone, Debug, Default)]
pub struct Animal {
    /// ph.a growingAge (<0 아기)
    pub age: i32,
    pub forced_age: i32,
    /// tm.bm inLove
    pub in_love: i32,
    pub love_cause: Option<u128>,
    /// 양: 색 0..15, 깎임 / 돼지: 안장 / 닭: 알 시간 / 늑대: 화남
    pub color: u8,
    pub sheared: bool,
    pub saddle: bool,
    pub egg_time: i32,
    /// tn.bt isChickenJockey (알 안 낳음, 탄 쪽이 없으면 사라질 수 있음, 경험치 10)
    pub jockey: bool,
    pub angry: bool,
    /// 늑대 (qa/ua): 길듦 (메타 16 깃발 4)·앉음 (1)·주인 UUID (17)·구걸 (19). 목걸이 색은 color
    pub tamed: bool,
    pub sitting: bool,
    pub owner: Option<u128>,
    pub begging: bool,
    pub eat_timer: i32,
    // ── rs-dim 6번: 오셀롯(ts)·토끼(tu)·말(tp) — color 를 고양이/토끼 종류로도 쓴다 ──
    /// 말 종류 (tp.cl): 0 말, 1 나귀, 2 노새, 3 좀비말, 4 스켈레톤말
    pub horse_type: i32,
    /// 말 변종 (tp.cm): 색 0..6 | 무늬 0..4 << 8
    pub horse_variant: i32,
    /// 말 갑옷 (tp.cx): 0 없음, 1 철, 2 금, 3 다이아
    pub armor: i32,
    /// 말 길들이기 진행 (tp.bq)
    pub temper: i32,
    /// tp.cF jumpStrength
    pub jump_strength: f64,
    /// tp.br 점프 세기 (C17 동작 5 → tp.v(int))
    pub jump_power: f32,
    /// tp.bq? C17 점프 세기 원값 0..100
    pub jump_charge: i32,
    pub chest: bool,
    pub bred: bool,
    pub eating: bool,
    /// 말 탄 사람 eid (tp.l riddenByEntity)
    pub rider: Option<i32>,
    /// C0C 조종 입력 (side, forward, jumping)
    pub steer: (f32, f32, bool),
    /// 길들일 때 50틱마다 (sd)
    pub buck_timer: i32,
    /// tp.bC 입 벌림 타이머 (0 닫힘, 1 로 두면 30틱 뒤 0 — 깃발 128)
    pub mouth_timer: i32,
    /// tp.bD 일어서기 타이머 (0 아님, 1 로 두면 20틱 뒤 0 — 깃발 64)
    pub rear_timer: i32,
    /// tp.bJ·bK 일어서기 보간 — tp.t_ 를 서버에서도 돌린다 (탄 사람 자리 tp.al 이 bK 를 쓴다)
    pub rear: f32,
    pub prev_rear: f32,
    /// tp.bE 말 인벤토리 (0 안장, 1 갑옷, 상자면 2..16) — xx ContainerHorseInventory 가 읽고 쓴다
    pub items: Vec<Option<Item>>,
    /// tp.bB 건초 먹기 지속 (50틱)
    pub eat_ticks: i32,
    /// ---- isrv12b ---- 북극곰·라마·앵무새 덧칸
    pub m12: m12::AnimalM12,
    /// ---- mob1165 ---- 1.16.5 동물 (거북·판다·여우·고양이·벌·호글린·스트라이더·상인 라마) 상태
    pub m16: m16::State,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Look {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub dyaw: f32,
    pub dpitch: f32,
    pub active: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct MoveHelper {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub speed: f64,
    pub active: bool,
}

pub struct Mob {
    pub eid: i32,
    pub kind: Kind,
    pub uuid: u128,
    pub b: Body,
    pub yaw: f32,
    pub pitch: f32,
    /// pr.aK rotationYawHead
    pub head_yaw: f32,
    /// pr.aI renderYawOffset (몸)
    pub body_yaw: f32,
    pub attrs: kinds::Attrs,
    pub health: f32,
    /// pr.hurtTime (빨갛게, 10)
    pub hurt_time: i32,
    /// pk.Z hurtResistantTime (무적, 20)
    pub hurt_resist: i32,
    /// pr.aX lastDamage
    pub last_damage: f32,
    pub death_time: i32,
    /// pr.aO recentlyHit (플레이어가 때리면 100)
    pub recently_hit: i32,
    pub attacking_player: Option<i32>,
    /// pr.bd revengeTarget / be revengeTimer (W 기준)
    pub revenge: Option<i32>,
    pub revenge_timer: i32,
    /// pr.bv lastAttacker 설정 틱 (HurtByTarget 가 비교)
    pub revenge_seq: i32,
    pub attack_target: Option<i32>,
    pub move_forward: f32,
    pub move_strafe: f32,
    pub jumping: bool,
    pub jump_ticks: i32,
    pub ai_speed: f32,
    pub look: Look,
    pub mv: MoveHelper,
    pub jump_pending: bool,
    pub nav: path::Navigator,
    pub tasks: ai::TaskList,
    pub targets: ai::TaskList,
    /// ps.a_ livingSoundTime
    pub living_sound: i32,
    /// ps.aQ entityAge (사라지기)
    pub entity_age: i32,
    /// pk.W ticksExisted
    pub ticks: i32,
    pub persistent: bool,
    pub fire: i32,
    /// pk.K 끝 `b(0, i > 0)` 로 마지막에 DataWatcher 0 bit0 에 넣은 값 (바뀌면 메타데이터를 보낸다)
    pub fire_flag: bool,
    pub air: i32,
    pub rng: JRand,
    pub x: Extra,
    /// 읽은 NBT 의 나머지 (모르는 칸 보존)
    pub nbt_extra: Compound,
    /// 0 손 1 신발 2 바지 3 갑옷 4 머리
    pub equipment: [Option<Item>; 5],
    /// ---- fix12s-mob ---- 1.12 vl.b 보조손 (HandItems[1]) — 1.12.2·1.16.5 서버에서만 읽고 쓴다 (스켈레톤 화살 adk.a(float)·토템 vp.e)
    pub offhand: Option<Item>,
    /// ---- fix12s-mob ---- 1.12 vp 손 쓰기 (c(ub.a) setActiveHand ~ cN() resetActiveHand): 쓴 틱 cL() (None = 안 씀)
    pub use_ticks: Option<i32>,
    /// ---- fix12s-mob ---- 1.12 vr.a(vf, float, float) 이동 도우미 STRAFE (앞, 옆) — 다음 update_move 가 한 번 쓴다
    pub strafe12: Option<(f32, f32)>,
    /// ---- fix12s-mob ---- 1.12 wq.a.d JUMPING 상태 (땅에 닿을 때까지 속도 유지)
    pub mv_jumping: bool,
    pub drop_chances: [f32; 5],
    pub can_pick_up: bool,
    pub no_ai: bool,
    /// ---- rest165 ---- 1.16 aqn.s(bool) setAggressive (aqn 깃발 14 의 0x04 — 좀비·드라운드 팔 들기). 1.16 근접(awf·axm)만 바꾼다
    pub aggressive: bool,
    pub custom_name: String,
    pub track: track::Tracker,
    /// 메타데이터를 다시 보내야 함
    pub meta_dirty: bool,
    pub removed: bool,
    /// 이번 틱 시야 결과 (ta EntitySenses)
    pub seen: Vec<(i32, bool)>,
    /// 슬라임 이동 도우미 (wb.d): 바라볼 yaw, 공격 중
    pub slime_turn: Option<(f32, bool)>,
    /// 이번 틱에 낼 소리 (이름, 크기, 높낮이)
    pub pending_sounds: Vec<(&'static str, f32, f32)>,
    /// qm EntityBodyHelper: rotationTicks, prevRenderYawHead
    pub body_ticks: i32,
    pub prev_head: f32,
    /// pr.bv 꽂힌 화살 수 (메타 9) / pr.at 빠지기 타이머
    pub arrows: i32,
    pub arrow_timer: i32,
    /// pr.g activePotionsMap (id 순서)
    pub effects: std::collections::BTreeMap<i32, crate::potion::Effect>,
    /// pr.i: 효과가 바뀌어 메타 7·8 다시 계산
    pub effects_dirty: bool,
    /// we.bn conversionTime (좀비 주민 치료 중이면 Some, 메타 14 = 1)
    pub convert: Option<i32>,
    /// py.a/b homePosition·maximumHomeDistance (None = −1, 집 없음) — 주민은 마을 중심·반지름
    pub home: Option<((i32, i32, i32), f32)>,
    /// pk.m ridingEntity 의 eid — 이 몹이 타고 있는 탈것 (/summon Riding 사슬)
    pub riding: Option<i32>,
    /// onInitialSpawn 에서 만든 기수 (wc 거미 기수 스켈레톤) — add() 가 세계에 넣고 태운다
    pub pending_rider: Option<Box<Mob>>,
    /// we.a(ok, pu) 아기 좀비 닭 기수: add() 가 둘레 닭에 태우거나(Nearby) 새 닭(New)을 먼저 넣고 태운다
    pub pending_mount: Option<PendingMount>,
    /// we.a zombie.spawnReinforcements (기본 + 연산 0 덤들)
    pub reinforce: f64,
    /// we.a(ow, float): super 가 참이고 노릴 것이 있으면 그 eid — 부르는 쪽이 Ctx 로 지원군을 굴린다
    pub pending_help: Option<i32>,
    /// pk.l riddenByEntity 가 있음 (ride_sync 가 매 틱 맞춘다 — 닭 기수 tn.C 사라짐 판정)
    pub ridden: bool,
    /// ps.bo leashed / bp leashedToEntity 의 eid / bq 읽은 Leash 태그 (crate::lead)
    pub leashed: bool,
    pub leash: Option<i32>,
    pub leash_tag: Option<Compound>,
    /// py.bm: 끈 때문에 rp 작업·집을 붙였음
    pub leash_follow: bool,
}

/// 다른 엔티티 한눈에 (플레이어 + 몹). AI 가 읽는다
#[derive(Clone, Debug)]
pub struct Ent {
    pub eid: i32,
    pub player: bool,
    pub kind: Option<Kind>,
    pub pos: DVec3,
    pub bb: Aabb,
    pub eye: f64,
    pub alive: bool,
    /// 크리에이티브/관전 (공격 대상 아님)
    pub invulnerable: bool,
    pub held: Option<i16>,
    pub child: bool,
    pub in_love: bool,
    pub sneaking: bool,
    pub yaw: f32,
    pub pitch: f32,
    pub width: f32,
    /// 몹이 지금 노리는 것 (HurtByTarget 의 도움 요청에서 씀)
    pub target: Option<i32>,
    /// 길든 늑대: (주인 UUID, 앉음)
    pub tame: Option<(u128, bool)>,
    /// ty.cm() 철 골렘 꽃 든 틱 (그 밖 0)
    pub rose: i32,
    /// 양 털 색 (tv.cl — 새끼 색 조합 tv.a(tm,tm)). 그 밖 0
    pub color: u8,
    /// 플레이어 투구 칸이 호박 (vo.c(wn): 엔더맨이 쳐다봐도 안 화남)
    pub pumpkin: bool,
    /// ---- mob1165 ---- 금 갑옷을 하나라도 입음 (bet.a(aqm) isWearingGold — 피글린이 안 노림)
    pub gold_armor: bool,
    /// vp.n() 엔더진드기가 플레이어 진주에서 나옴 (엔더맨 대상)
    pub player_spawned: bool,
    /// bfw.bB 헤엄 상태 (플래그 4) 근사: 달리기 중이고 날지 않고 관전 아님. 물 판정은 쓰는 쪽에서
    pub swimming: bool,
    /// ---- raid1165 ---- 엔티티 UUID (벌 aqs AngryAt — 화난 대상 비교·저장)
    pub uuid: u128,
}

/// AI·물리가 세계를 읽는 손잡이
pub struct Ctx<'a> {
    pub w: &'a World,
    pub ents: &'a [Ent],
    pub tick: u64,
    pub day_time: i64,
    pub raining: bool,
    pub difficulty: u8,
    pub griefing: bool,
    pub mob_loot: bool,
    /// adm.ab skylightSubtracted
    pub sky_sub: i32,
    /// ---- isrv12c ---- 1.12 amr maxEntityCramming (1.8.9 서버는 0 = 끔)
    pub cramming: i32,
}

/// 몹이 세계에 미치는 일 (틱 끝에 적용)
pub enum Fx {
    /// 몹이 엔티티를 때림 (ps.r attackEntityAsMob)
    Attack { by: i32, target: i32, damage: f32, knock: i32, fire: i32 },
    Explode { by: i32, x: f64, y: f64, z: f64, power: f32, grief: bool },
    Spawn(Box<Mob>),
    /// we.cq 좀비 주민 → 주민 (서버가 있어야 onInitialSpawn)
    Cure { eid: i32 },
    Drop { x: f64, y: f64, z: f64, item: Item, vy_add: f32, vx_add: f32, vz_add: f32 },
    SetBlock { x: i32, y: i32, z: i32, state: u16, effect: bool },
    /// we.a(ow, float) 좀비 지원군: 넣고 → 대상 → onInitialSpawn(무리 자료 없음)
    Reinforce { mob: Box<Mob>, target: i32 },
    Sound { name: &'static str, x: f64, y: f64, z: f64, vol: f32, pitch: f32 },
    Status { eid: i32, status: i8 },
    /// ---- sp1165b ---- bal.fr 판다 재채기: 재채기한 판다 상자를 10 넓혀 그 안 판다(자기 포함) 중 어른·땅 위·물 밖·한가(bal.fh) 면 dK jumpFromGround
    PandaSneeze { eid: i32 },
    /// 다른 철 골렘에게: sg 가 부르는 ty.s().n() (길 멈춤) · ty.a(false) (꽃 내려놓기 → 상태 11)
    Golem { eid: i32, stop_nav: bool, drop_rose: bool },
    /// agh.a(adm, cj, boolean) toggleDoor (ru 문 열기·닫기)
    Door { x: i32, y: i32, z: i32, open: bool },
    /// sb.e: 마을 문 열기 제한 수 +1 (te.b)
    DoorRestrict { village: u32, door: (i32, i32, i32) },
    Animation { eid: i32, anim: u8 },
    Xp { x: f64, y: f64, z: f64, amount: i32 },
    Arrow { by: i32, target: i32, force: f32 },
    /// 다른 몹에게 대상 정해주기 (HurtByTarget 도움 요청)
    SetTarget { eid: i32, target: i32 },
    /// S28 세계 사건 (adm.a(wn, int, cj, int)) — 박쥐 1015 등
    Effect { id: i32, x: i32, y: i32, z: i32 },
    /// ---- raid1165 ---- 세계 사건 + 자료 (2001 블록 조각 등)
    EffectData { id: i32, x: i32, y: i32, z: i32, data: i32 },
    /// 가스트·블레이즈 화염구 (crate::fireball)
    Fireball { by: i32, small: bool, pos: (f64, f64, f64), accel: (f64, f64, f64), power: i32, seed: i64 },
    /// 말이 안장 없는 기수를 떨군다 (sd.e)
    Dismount { eid: i32 },
    /// 가디언 레이저 (vt.a): 간접 마법 피해 + 공격 속성 피해를 따로
    GuardianBeam { by: i32, target: i32, magic: f32, melee: f32 },
    /// 가시 반사 (vt.a(ow,float) → ow.a(pk) thorns)
    Thorns { by: i32, target: i32, damage: f32 },
    /// 엘더 저주 (vt.E): 50칸 안 플레이어 채굴 피로 III + S2B 10
    ElderCurse { x: f64, y: f64, z: f64 },
    /// 위더 해골 (xd EntityWitherSkull): 머리 자리·방향·파란 해골
    Skull { by: i32, head: i32, x: f64, y: f64, z: f64, dir: (f64, f64, f64), blue: bool },
    /// 주민 짝의 n(true) (먹고 Willing — villager.rs)
    VillagerWilling { eid: i32 },
    /// rk.g giveBirth
    VillagerBirth { parent: i32, partner: i32 },
    /// 속도를 정해 던진 아이템 (sj — 줍기 지연 10)
    Throw { x: f64, y: f64, z: f64, item: Item, v: (f64, f64, f64) },
    /// adm.b(cj, true) destroyBlock (떨굼)
    DestroyBlock { x: i32, y: i32, z: i32 },
    /// qv.g: 새끼를 낳음 → 사랑 원인 플레이어(내 것, 없으면 짝 것)에 stat.animalsBred, 소(to·tr)면 breedCow
    Bred { mate: i32, cause: Option<u128>, cow: bool },
    /// wa.a(ow): 화살로 죽인 스켈레톤 — 쏜 플레이어와 수평 거리² ≥ 2500 이면 snipeSkeleton
    Snipe { shooter: i32, x: f64, z: f64 },
    /// 상자에 닿는 플레이어 모두에게 업적 (uk.b killWither: 위더 상자 + (50, 100, 50))
    AchieveBox { min: (f64, f64, f64), max: (f64, f64, f64), name: &'static str },
    /// aja.a(adm, cj, pk): 몹이 레드스톤 광석을 밟음 → 빛남
    RedstoneOre { x: i32, y: i32, z: i32 },
    /// qw.e 당근 낚싯대 닳음 (탄 플레이어 eid, 양)
    PigStick { player: i32, amount: i32 },
    /// 한 플레이어에게 업적 (tt.e flyPig)
    Achieve { player: i32, name: &'static str },
    /// ps.a(send, drop) clearLeashed (lead.rs)
    Unleash { eid: i32, send: bool, drop: bool },
    /// 주민이 맞음·죽음 → 마을 명성·짝짓기 철
    Village { eid: i32, ev: villager::VEvent },
    /// ---- isrv12b ---- 1.12.2 몹 (투사체·양 색·효과·카라반)
    M12(m12::M12Fx),
    /// ---- raid1165 ---- 1.16 벌 (벌집 들기·침)
    Bee(bee::BeeFx),
    Raid(raid::RaidFx),
}

/// 다른 레인이 채우는 자리 (활·경험치 구슬은 rs-craft)
#[derive(Default)]
pub struct Hooks {
    /// 스켈레톤 화살 (쏜 몹 eid, 대상 eid, 힘 0..1). None 이면 쏘지 않는다
    pub shoot_arrow: Option<fn(&mut Server, i32, i32, f32)>,
    /// 경험치 구슬 (x, y, z, 양). None 이면 버린다
    pub drop_xp: Option<fn(&mut Server, f64, f64, f64, i32)>,
}

#[derive(Default)]
pub struct Mobs {
    pub list: Vec<Mob>,
    /// 몹을 꺼낸 청크 (다시 저장할 때 Entities 를 고쳐 쓴다)
    pub ingested: HashSet<(i32, i32)>,
    /// 새로 만든 청크 (꾸미기 끝나면 동물 스폰 — SpawnerAnimals.performWorldGenSpawning)
    pub fresh: HashSet<(i32, i32)>,
    pub next_eid: i32,
    pub hooks: Hooks,
    pub rng: Option<JRand>,
    /// 마지막 틱 몹 수 (시험·디버그)
    pub stats: Stats,
    /// 자연 스폰 끄기 (시험용)
    pub no_natural: bool,
}

#[derive(Default, Clone, Copy, Debug)]
pub struct Stats {
    pub spawned_natural: u64,
    pub spawned_chunk: u64,
    pub spawned_spawner: u64,
    pub despawned: u64,
    pub died: u64,
    pub path_calls: u64,
}

impl Mobs {
    pub fn rng(&mut self) -> &mut JRand {
        self.rng.get_or_insert_with(|| JRand::new(crate::level::now_ms() ^ 0x6D6F62))
    }
    pub(crate) fn alloc_eid(&mut self) -> i32 {
        // 플레이어 eid(1..), 아이템 엔티티(1_000_000..) 와 안 겹치게
        if self.next_eid < 100_000_000 {
            self.next_eid = 100_000_000;
        }
        self.next_eid += 1;
        self.next_eid
    }
}

impl Mob {
    pub fn new(kind: Kind, x: f64, y: f64, z: f64, seed: i64) -> Mob {
        let (w, h) = kind.size();
        let attrs = kind.attrs();
        let mut rng = JRand::new(seed);
        let uuid = ((rng.next_long() as u64 as u128) << 64) | rng.next_long() as u64 as u128;
        // we.aX: zombie.spawnReinforcements 기본 = V.nextDouble() × 0.1F (vw 는 굴린 뒤 0 으로)
        let reinforce = match kind {
            Kind::Zombie => rng.next_double() * 0.1f32 as f64,
            Kind::PigZombie => {
                rng.next_double();
                0.0
            }
            _ => 0.0,
        };
        let x_state = if let Some(e) = more::extra_for(kind, &mut rng).or_else(|| nether::extra_for(kind)).or_else(|| guardian::extra_for(kind)).or_else(|| wither::extra_for(kind)).or_else(|| m12::extra_for(kind)).or_else(|| m16::extra_for(kind)) { e } else { match kind {
            Kind::Zombie => Extra::Zombie { child: false, kind: ZombieKind::Plain, profession: 0 },
            Kind::Skeleton => Extra::Skeleton { kind: SkeletonKind::Normal, attack_time: -1, seen_ticks: 0 },
            Kind::Creeper => Extra::Creeper { state: -1, ignited: false, powered: false, since_ignited: 0, last_since: 0, fuse: 30, radius: 3 },
            Kind::Spider => Extra::Spider,
            Kind::Slime => Extra::Slime { size: 1, jump_delay: 0, squish: 0.0, was_on_ground: false },
            Kind::Enderman => Extra::Enderman { carried: 0, screaming: false, bm: false, tp: false },
            _ => Extra::Animal(Animal {
                egg_time: if kind == Kind::Chicken { rng.next_int_n(6000) + 6000 } else { 0 },
                color: if kind == Kind::Wolf { 14 } else { 0 },
                // tp.aX: by().b(bt) — horse.jumpStrength 속성 기본 0.7. NBT 로 소환한 말도 이 값을 쓴다
                jump_strength: if kind == Kind::Horse { 0.7 } else { 0.0 },
                // tp.da(): 말 인벤토리 InventoryBasic("HorseChest", 2)
                items: if kind == Kind::Horse { vec![None; 2] } else { Vec::new() },
                ..Default::default()
            }),
        } };
        let mut m = Mob {
            eid: 0,
            kind,
            uuid,
            b: Body::new(x, y, z, w, h),
            yaw: 0.0,
            pitch: 0.0,
            head_yaw: 0.0,
            body_yaw: 0.0,
            attrs,
            health: attrs.max_health as f32,
            hurt_time: 0,
            hurt_resist: 0,
            last_damage: 0.0,
            death_time: 0,
            recently_hit: 0,
            attacking_player: None,
            revenge: None,
            revenge_timer: 0,
            revenge_seq: 0,
            attack_target: None,
            move_forward: 0.0,
            move_strafe: 0.0,
            jumping: false,
            jump_ticks: 0,
            ai_speed: 0.0,
            look: Look::default(),
            mv: MoveHelper::default(),
            jump_pending: false,
            nav: path::Navigator::default(),
            tasks: ai::TaskList::default(),
            targets: ai::TaskList::default(),
            living_sound: 0,
            entity_age: 0,
            ticks: 0,
            persistent: false,
            fire: 0,
            fire_flag: false,
            air: 300,
            rng,
            x: x_state,
            nbt_extra: Compound::new(),
            equipment: Default::default(),
            offhand: None,
            use_ticks: None,
            strafe12: None,
            mv_jumping: false,
            drop_chances: [0.085; 5],
            can_pick_up: false,
            no_ai: false,
            aggressive: false,
            custom_name: String::new(),
            track: track::Tracker::default(),
            meta_dirty: false,
            removed: false,
            riding: None,
            seen: Vec::new(),
            slime_turn: None,
            pending_sounds: Vec::new(),
            body_ticks: 0,
            prev_head: 0.0,
            arrows: 0,
            arrow_timer: 0,
            effects: Default::default(),
            effects_dirty: false,
            convert: None,
            home: None,
            pending_rider: None,
            pending_mount: None,
            ridden: false,
            reinforce,
            pending_help: None,
            leashed: false,
            leash: None,
            leash_tag: None,
            leash_follow: false,
        };
        m.b.climber = kind.spider();
        m.b.slow_fall = kind == Kind::Chicken;
        ai::setup_tasks(&mut m);
        // ---- raid1165 ---- 습격자 goal (1.16.5 서버만)
        raid::add_tasks(&mut m);
        m
    }

    pub fn alive(&self) -> bool {
        !self.removed && self.health > 0.0
    }
    pub fn child(&self) -> bool {
        match &self.x {
            Extra::Zombie { child, .. } => *child,
            Extra::Nether(nether::NExtra::PigZombie { child, .. }) => *child,
            Extra::Animal(a) => a.age < 0,
            Extra::More(more::MoreExtra::Villager { age, .. }) => *age < 0,
            Extra::M16(s) => s.baby,
            _ => false,
        }
    }
    pub fn eye_height(&self) -> f32 {
        // ---- mods v5 5단계 ----
        if let Extra::V5(v) = &self.x {
            return v.def.eye;
        }
        let mut e = self.kind.eye(self.b.height);
        // ---- mob1165 ---- 아기 (bej 0.93 · bes 0.93 · bah h×0.85 — 1.16 아기는 크기 절반이라 kind.eye 가 h 비례가 아니면 따로)
        if matches!(self.kind, Kind::M16(m16::N16::Drowned | m16::N16::Piglin)) && self.child() {
            e = 0.93;
        }
        if self.kind == Kind::M16(m16::N16::Fox) && self.child() {
            e = self.b.height * 0.85;
        }
        if matches!(self.kind, Kind::Zombie | Kind::PigZombie) && self.child() {
            e -= 0.81;
        }
        e
    }
    pub fn slime_size(&self) -> i32 {
        match &self.x {
            Extra::Slime { size, .. } => *size,
            _ => 1,
        }
    }
    pub fn max_health(&self) -> f32 {
        self.attrs.max_health as f32
    }
    /// 아기·슬라임 크기를 반영한 몸 크기 다시 맞추기 (ph.a(boolean) setScaleForAge, wb.a(int) setSlimeSize)
    pub fn refresh_size(&mut self) {
        // ---- mods v5 5단계 ---- 정의 히트박스
        let v5 = if let Extra::V5(v) = &self.x { Some((v.def.width, v.def.height)) } else { None };
        let (w, h) = v5.or_else(|| nether::size(self)).or_else(|| guardian::size(self)).or_else(|| m16::size(self)).unwrap_or_else(|| self.kind.size());
        let scale = match self.kind {
            Kind::Slime | Kind::LavaSlime => self.slime_size() as f32,
            _ if self.child() => 0.5,
            _ => 1.0,
        };
        self.b.set_size(w * scale, h * scale);
        let p = self.b.pos;
        self.b.set_position(p.x, p.y, p.z);
    }
    /// wb.a(int) setSlimeSize: 크기 → 체력 size², 속도 0.2+0.1·size, 경험치 size
    pub fn set_slime_size(&mut self, s: i32) {
        if let Extra::Slime { size, .. } = &mut self.x {
            *size = s;
        }
        self.attrs.max_health = (s * s) as f64;
        self.attrs.speed = (0.2f32 + 0.1f32 * s as f32) as f64;
        self.health = self.attrs.max_health as f32;
        self.refresh_size();
        self.meta_dirty = true;
    }
    pub fn set_age(&mut self, age: i32) {
        if let Extra::Animal(a) = &mut self.x {
            a.age = age;
        }
        if let Extra::More(more::MoreExtra::Villager { age: v, .. }) = &mut self.x {
            *v = age;
        }
        self.refresh_size();
        self.meta_dirty = true;
    }
    pub fn ent(&self) -> Ent {
        let (in_love, held) = match &self.x {
            Extra::Animal(a) => (a.in_love > 0, None),
            _ => (false, self.equipment[0].as_ref().map(|i| i.id)),
        };
        Ent {
            eid: self.eid,
            player: false,
            kind: Some(self.kind),
            pos: self.b.pos,
            bb: self.b.bb,
            eye: self.eye_height() as f64,
            alive: self.alive(),
            invulnerable: false,
            held,
            child: self.child(),
            in_love,
            sneaking: false,
            yaw: self.yaw,
            pitch: self.pitch,
            width: self.b.width,
            target: self.attack_target,
            tame: match &self.x {
                Extra::Animal(a) if a.tamed => a.owner.map(|o| (o, a.sitting)),
                _ => None,
            },
            rose: match &self.x {
                Extra::More(more::MoreExtra::Golem { rose, .. }) if self.kind == Kind::IronGolem => *rose,
                _ => 0,
            },
            color: match &self.x {
                Extra::Animal(a) if self.kind == Kind::Sheep => a.color,
                _ => 0,
            },
            pumpkin: false,
            gold_armor: false,
            player_spawned: matches!(&self.x, Extra::More(more::MoreExtra::Endermite { player_spawned: true, .. })),
            swimming: false,
            uuid: self.uuid,
        }
    }
    /// pk.b(x,y,z,yaw,pitch) setLocationAndAngles
    pub fn place(&mut self, x: f64, y: f64, z: f64, yaw: f32, pitch: f32) {
        self.b.set_position(x, y, z);
        self.b.prev = self.b.pos;
        self.yaw = yaw;
        self.pitch = pitch;
        self.head_yaw = yaw;
        self.body_yaw = yaw;
    }
}

pub fn player_ent(p: &crate::player::Player) -> Ent {
    Ent {
        eid: p.eid,
        player: true,
        kind: None,
        pos: DVec3::new(p.x, p.y, p.z),
        bb: p.bb(),
        eye: if p.sneaking { 1.54 } else { 1.62 },
        // 관전자는 몹에게 없는 것과 같다 (정품 getClosestPlayer·대상·밀기 모두 관전 제외)
        alive: p.joined && !p.dead && p.health > 0.0 && p.mode != 3,
        invulnerable: p.mode == 1 || p.mode == 3,
        held: p.inv.held_item().map(|i| i.id),
        child: false,
        in_love: false,
        sneaking: p.sneaking,
        yaw: p.yaw,
        pitch: p.pitch,
        width: if p.sleeping || p.dead { 0.2 } else { 0.6 },
        target: None,
        tame: None,
        rose: 0,
        color: 0,
        // 투구 칸 (wm.b[3]) 이 호박(86)
        pumpkin: p.inv.armor[3].as_ref().is_some_and(|a| a.id == 86),
        gold_armor: p.inv.armor.iter().any(|a| a.as_ref().is_some_and(|a| (314..=317).contains(&a.id))),
        player_spawned: false,
        swimming: p.sprinting && !p.flying && p.mode != 3,
        uuid: p.uuid,
    }
}

impl Ctx<'_> {
    pub fn ent(&self, eid: i32) -> Option<&Ent> {
        self.ents.iter().find(|e| e.eid == eid)
    }
    /// adm.a(pk, double) getClosestPlayerToEntity (관전 빼고). range < 0 이면 제한 없음
    pub fn closest_player(&self, pos: DVec3, range: f64) -> Option<&Ent> {
        let mut best: Option<(&Ent, f64)> = None;
        for e in self.ents.iter().filter(|e| e.player && e.alive) {
            let d = dist_sq(e.pos, pos);
            if (range < 0.0 || d < range * range) && best.is_none_or(|(_, b)| d < b) {
                best = Some((e, d));
            }
        }
        best.map(|(e, _)| e)
    }
    /// adm.o(cj) getLightBrightness 에 쓰는 빛 (getLightFromNeighbors 의 간단판: 그 칸의 max(하늘-뺌, 블록))
    pub fn light(&self, x: i32, y: i32, z: i32) -> i32 {
        if y >= 256 {
            return 15 - self.sky_sub;
        }
        if y < 0 {
            return 0;
        }
        let s = self.w.light(true, x, y, z) as i32 - self.sky_sub;
        let b = self.w.light(false, x, y, z) as i32;
        s.max(b).max(0)
    }
    /// 하늘빛 뺌 없이 (adm.b(ads.a, pos))
    pub fn sky_light(&self, x: i32, y: i32, z: i32) -> i32 {
        if !(0..256).contains(&y) {
            return 15;
        }
        self.w.light(true, x, y, z) as i32
    }
    pub fn block_light(&self, x: i32, y: i32, z: i32) -> i32 {
        if !(0..256).contains(&y) {
            return 0;
        }
        self.w.light(false, x, y, z) as i32
    }
    /// anp.n lightBrightnessTable (겉세계 최소 0)
    pub fn brightness(&self, x: i32, y: i32, z: i32) -> f32 {
        let b = brightness_of(self.light(x, y, z));
        // ann.p (WorldProviderHell generateLightBrightnessTable): 바닥 0.1
        if self.w.dim == -1 {
            b * (1.0 - 0.1) + 0.1
        } else {
            b
        }
    }
    /// adm.i(cj) canSeeSky: 높이표 이상
    pub fn can_see_sky(&self, x: i32, y: i32, z: i32) -> bool {
        match self.w.chunks.get(&(x >> 4, z >> 4)) {
            Some(c) => y >= c.height[(((z & 15) << 4) | (x & 15)) as usize],
            None => false,
        }
    }
    /// adm.w isDaytime: skylightSubtracted < 4
    pub fn daytime(&self) -> bool {
        self.sky_sub < 4
    }
    /// ---- rest165 ---- 1.16 brx.M() isDay: !dimensionType.hasFixedTime() && skyDarken < 4 — 네더(−1)·엔드(1)는 고정 시간이라 늘 거짓
    pub fn is_day16(&self) -> bool {
        self.w.dim == 0 && self.daytime()
    }
    pub fn block(&self, x: i32, y: i32, z: i32) -> u16 {
        if !(0..256).contains(&y) {
            return 0;
        }
        self.w.get(x, y, z)
    }
}

pub fn brightness_of(light: i32) -> f32 {
    let f1 = 1.0f32 - light.clamp(0, 15) as f32 / 15.0;
    (1.0 - f1) / (f1 * 3.0 + 1.0)
}

pub fn dist_sq(a: DVec3, b: DVec3) -> f64 {
    let (x, y, z) = (a.x - b.x, a.y - b.y, a.z - b.z);
    x * x + y * y + z * z
}

/// adm.a(float) calculateSkylightSubtracted (비·천둥 반영)
pub fn sky_subtracted(day_time: i64, rain: f32, thunder: f32) -> i32 {
    sky_subtracted_angle(celestial_angle(day_time), rain, thunder)
}

/// adm.a(float) 를 하늘 각도로 (엔드 anp.a = 0.0, 네더 ann.a = 0.5)
pub fn sky_subtracted_angle(f: f32, rain: f32, thunder: f32) -> i32 {
    let mut f1 = 1.0 - ((f * std::f32::consts::PI * 2.0).cos() * 2.0 + 0.5);
    f1 = f1.clamp(0.0, 1.0);
    f1 = 1.0 - f1;
    f1 = (f1 as f64 * (1.0 - (rain * 5.0) as f64 / 16.0)) as f32;
    f1 = (f1 as f64 * (1.0 - (thunder * 5.0) as f64 / 16.0)) as f32;
    f1 = 1.0 - f1;
    (f1 * 11.0) as i32
}

/// anp.a(long, float) calculateCelestialAngle
pub fn celestial_angle(day_time: i64) -> f32 {
    let j = (day_time % 24000) as i32;
    let mut f = (j as f32 + 1.0) / 24000.0 - 0.25;
    if f < 0.0 {
        f += 1.0;
    }
    if f > 1.0 {
        f -= 1.0;
    }
    let f2 = f;
    f = 1.0 - (((f as f64 * std::f64::consts::PI).cos() + 1.0) / 2.0) as f32;
    f2 + (f - f2) / 3.0
}

// ───────── 서버 연결 ─────────

/// 서버 틱에서 한 번 (server.rs do_tick: 아이템 엔티티 다음)
pub fn tick(srv: &mut Server) {
    nether::set_dim(srv.world.dim);
    living::set_v12(crate::v1122::combat::on(srv)); // ---- s1122 ----
    let _t = crate::prof::Mark::new();
    guardian::tick_spawns(srv);
    _t.done(&mut srv.prof, "mob.guardian_tick_spawns");
    // anj.a(adm, dn): 새로 읽은 청크의 TileTicks (tileticks.rs)
    let _t = crate::prof::Mark::new();
    crate::tileticks::ingest(srv);
    _t.done(&mut srv.prof, "mob.tileticks_ingest");
    let _t = crate::prof::Mark::new();
    store::ingest(srv);
    _t.done(&mut srv.prof, "mob.store_ingest");
    let _t = crate::prof::Mark::new();
    spawn::tick_spawning(srv);
    _t.done(&mut srv.prof, "mob.spawn_tick_spawning");
    // WorldServer.tick: villageCollectionObj.tick() 은 엔티티 갱신 앞
    let _t = crate::prof::Mark::new();
    crate::village::tick(srv);
    _t.done(&mut srv.prof, "mob.village_tick");
    // le.c: this.d.a() VillageSiege — 마을 틱 바로 뒤
    let _t = crate::prof::Mark::new();
    crate::siege::tick(srv);
    _t.done(&mut srv.prof, "mob.siege_tick");
    let _t = crate::prof::Mark::new();
    villager::find_village(srv);
    _t.done(&mut srv.prof, "mob.villager_find_village");
    let _t = crate::prof::Mark::new();
    villager::golem_village(srv);
    _t.done(&mut srv.prof, "mob.villager_golem_village");
    let _t = crate::prof::Mark::new();
    villager::snapshot(srv);
    _t.done(&mut srv.prof, "mob.villager_snapshot");
    let _t = crate::prof::Mark::new();
    crate::lead::resolve_pending(srv);
    _t.done(&mut srv.prof, "mob.lead_resolve_pending");
    // ---- mods v5 5단계 ---- 모드 몹 훅: 쌓인 사건 → tick (정품 AI 작업 자리). 몹 틱 뒤 그 틱 사건
    let _t = crate::prof::Mark::new();
    crate::v5::ent::before_mobs(srv);
    _t.done(&mut srv.prof, "mob.v5_ent_before_mobs");
    crate::v7::before_mobs(srv); // ---- mods v7 몸 ---- NO_PUSH 목록
    m12::snapshot(&srv.mobs.list); // ---- isrv12b ---- 라마 카라반
    let _t = crate::prof::Mark::new();
    living::tick_mobs(srv);
    _t.done(&mut srv.prof, "mob.living_tick_mobs");
    let _t = crate::prof::Mark::new();
    crate::v5::ent::after_mobs(srv);
    _t.done(&mut srv.prof, "mob.v5_ent_after_mobs");
    let _t = crate::prof::Mark::new();
    villager::pick_up(srv);
    _t.done(&mut srv.prof, "mob.villager_pick_up");
    // ps.m looting: canPickUpLoot 몹 줍기 (mob/loot.rs)
    let _t = crate::prof::Mark::new();
    loot::pick_up(srv);
    _t.done(&mut srv.prof, "mob.loot_pick_up");
    let _t = crate::prof::Mark::new();
    ride_sync(srv);
    _t.done(&mut srv.prof, "mob.ride_sync");
    let _t = crate::prof::Mark::new();
    track::tick(srv);
    _t.done(&mut srv.prof, "mob.track_tick");
    // ---- mob1165 ---- 1.16 spawn-animals·spawn-npcs 끔: 보인 뒤(트래커 다음) 지움 표시 → 다음 틱 트래커가 없앰
    m16::props_remove(srv);
    // 말 탄 사람 자리 맞추기 (tp.al updateRidden)
    let _t = crate::prof::Mark::new();
    more2::after_mobs(srv);
    _t.done(&mut srv.prof, "mob.more2_after_mobs");
    // 돼지 탄 사람 자리 (pk.al)
    let _t = crate::prof::Mark::new();
    pig::after_mobs(srv);
    _t.done(&mut srv.prof, "mob.pig_after_mobs");
    // ---- mods v7 몸 ---- 모드 몹에 탄 플레이어 자리(좌석)·바뀐 좌석 보내기
    let _t = crate::prof::Mark::new();
    crate::v7::after_mobs(srv);
    _t.done(&mut srv.prof, "mob.v7_after_mobs");
    // ---- animlib ---- 서버 모드가 튼 클립: 시간·새로 보게 된 사람에게 보내기·사건 시각
    #[cfg(feature = "mods")]
    crate::animlib::srv::tick(srv);
}

/// pk.a(pk) mountEntity: rider 의 m 을 vehicle 로, S1B(Attach Entity) 로 알린다.
/// 정품은 고리(순환) 검사도 하지만 /summon 사슬은 한 방향이라 그대로 둔다.
pub fn mount(srv: &mut Server, rider: i32, vehicle: i32) {
    let Some(i) = srv.mobs.list.iter().position(|m| m.eid == rider) else { return };
    // 정품 pk.a(pk): 이 탈것에 이미 타고 있던 엔티티의 m 을 끊는다
    for o in srv.mobs.list.iter_mut() {
        if o.eid != rider && o.riding == Some(vehicle) {
            o.riding = None;
        }
    }
    srv.mobs.list[i].riding = Some(vehicle);
    let mut o = crate::proto::Out::id(0x1B);
    o.i32(rider).i32(vehicle).u8(0);
    srv.broadcast(o);
}

/// pk.an() getMountedYOffset — 탈것별 정품 값 (pk.an = 높이×0.75, wc = ×0.5)
pub fn mounted_offset(m: &Mob) -> f64 {
    match m.kind {
        Kind::Spider | Kind::CaveSpider => m.b.height as f64 * 0.5,
        _ => m.b.height as f64 * 0.75,
    }
}

/// pk.am() getYOffset — 탄 쪽별 정품 값 (wn/we/wa = −0.35, 아기 좀비 0, 박쥐 0.2)
pub fn rider_offset(m: &Mob) -> f64 {
    match m.kind {
        Kind::Zombie | Kind::PigZombie | Kind::Skeleton => {
            if m.child() {
                0.0
            } else {
                -0.35
            }
        }
        Kind::Bat => 0.2,
        _ => 0.0,
    }
}

/// pk.K(): 탈것이 죽으면 내린다 / pk.al() updateRidden: 탄 몹을 탈것 위에 놓는다.
/// y = 탈것 y + 탈것 an() + 탄 쪽 am() (pk.al: `t + an() + l.am()`).
/// 수레(va.an=0)·보트(ux.an=−0.3, yaw 쪽 0.4)·닭(tn.al 0.1 앞)·말(tp.al 일어서기)도 같은 식.
fn ride_sync(srv: &mut Server) {
    let ridden: Vec<i32> = srv.mobs.list.iter().filter_map(|m| m.riding).collect();
    for m in srv.mobs.list.iter_mut() {
        m.ridden = ridden.contains(&m.eid);
    }
    for i in 0..srv.mobs.list.len() {
        let Some(v) = srv.mobs.list[i].riding else { continue };
        let rider_off = rider_offset(&srv.mobs.list[i]);
        let mob_veh = srv.mobs.list.iter().find(|m| m.eid == v).map(|m| {
            let rear = match &m.x {
                Extra::Animal(a) if m.kind == Kind::Horse => a.prev_rear,
                _ => 0.0,
            };
            (m.alive(), m.b.pos.x, m.b.pos.y, m.b.pos.z, m.b.height, m.kind, m.body_yaw, rear)
        });
        let cart = crate::vehicle::with(|s| s.carts.iter().find(|c| c.eid == v && !c.removed).map(|c| (c.x, c.y, c.z)));
        let boat = crate::vehicle::with(|s| s.boats.iter().find(|b| b.eid == v && !b.removed).map(|b| (b.x, b.y, b.z, b.yaw)));
        let pos = match (mob_veh, cart, boat) {
            (Some((true, x, y, z, h, kind, yaw, rear)), _, _) => {
                let rad = (yaw as f64).to_radians();
                match kind {
                    // tn.al (닭): x + 0.1 sin, z − 0.1 cos, y + 높이×0.5
                    Kind::Chicken => (x + 0.1 * rad.sin(), y + h as f64 * 0.5 + rider_off, z - 0.1 * rad.cos()),
                    // tp.al (말): 일어서기 bK 면 0.7 앞·0.15 위
                    Kind::Horse => (x + 0.7 * rear as f64 * rad.sin(), y + h as f64 * 0.75 + rider_off + 0.15 * rear as f64, z - 0.7 * rear as f64 * rad.cos()),
                    _ => (x, y + mounted_offset_of(h, kind) + rider_off, z),
                }
            }
            // va.al (수레): x,z 그대로, y + 0 + am
            (_, Some((x, y, z)), _) => (x, y + rider_off, z),
            // ux.al (보트): yaw 쪽 0.4, y − 0.3 + am
            (_, _, Some((x, y, z, yaw))) => {
                let rad = (yaw as f64).to_radians();
                (x + rad.cos() * 0.4, y - 0.3 + rider_off, z + rad.sin() * 0.4)
            }
            // ---- onecmd ---- 떨어지는 블록·아이템·거치대 등 일반 탈것 (ride.rs): y + 탈것.an() + am
            _ if mob_veh.is_none() && crate::ride::vehicle_pos(srv, v).is_some() => {
                let (x, y, z, an) = crate::ride::vehicle_pos(srv, v).unwrap();
                (x, y + an + rider_off, z)
            }
            _ => {
                // 탈것이 없거나 죽음 → pk.a(null): 탈것 상자 위에 내려놓는다
                let m = &mut srv.mobs.list[i];
                if let Some((_, x, y, z, h, _, _, _)) = mob_veh {
                    m.b.set_position(x, y + h as f64, z);
                }
                m.riding = None;
                let mut o = crate::proto::Out::id(0x1B);
                o.i32(m.eid).i32(-1).u8(0);
                srv.broadcast(o);
                continue;
            }
        };
        srv.mobs.list[i].b.set_position(pos.0, pos.1, pos.2);
    }
}

/// 높이·종류로 an() — 몹 구조체 없이 (위 match 에서 이미 빌렸다)
fn mounted_offset_of(h: f32, kind: Kind) -> f64 {
    match kind {
        Kind::Spider | Kind::CaveSpider => h as f64 * 0.5,
        _ => h as f64 * 0.75,
    }
}

/// 새 몹을 세계에 넣는다 (eid 매김, 다음 추적 때 보내짐)
pub fn add(srv: &mut Server, mut m: Mob) -> i32 {
    m.eid = srv.mobs.alloc_eid();
    let eid = m.eid;
    // ---- raid1165 ---- finalizeSpawn 때(eid 0) 정한 습격자 칸을 새 eid 로
    if crate::flat::on() && raid::is_raider(m.kind) {
        raid::adopt(eid);
    }
    // ---- 버전 사슬 ---- 1.7.10 sg EntityList 에 없는 몹(토끼·수호자·엔더마이트)은 어디서 만들어도 세계에 안 들어간다
    // (정품 1.7 은 애초에 만드는 코드가 없다 — 스폰 목록은 spawn.rs, 바다 유적은 생성 설정에서 끔. 여기는 남은 길(엔더 진주 등)의 막이)
    if !srv.props.ver.has_entity(m.kind.net_id() as i32) {
        return eid;
    }
    // le.a(pk) spawnEntityInWorld: spawn-animals 가 꺼져 있으면 동물(tm)·물 몹(tz), spawn-npcs 가 꺼져 있으면 주민(wh)은 J() 로 바로 죽는다
    // (알·번식·/summon·차원 이동 모두). 청크에서 읽은 몹은 add_loaded (adm.a(Collection) loadEntities 는 이 검사가 없다)
    // ---- mob1165 ---- 1.16.5 서버는 aag.tick 꼴: 들어간 뒤 그 엔티티 틱에서 ad() 로 지움 (m16::props_remove) — 받는 쪽은 생겼다 사라짐을 본다
    if !crate::flat::on() && ((!srv.props.spawn_animals && (m.kind.animal() || m.kind == Kind::Squid)) || (!srv.props.spawn_npcs && m.kind == Kind::Villager)) {
        return eid;
    }
    // ---- mods v6 서버 ---- ENTITY_SPAWN PRE: 막으면 바로 위 spawn-animals 거절과 같이 세계에 안 들어감 (spawnEntityInWorld 가 거짓)
    let v6 = crate::v5::event::wants(srv, crate::v5::event::kind::ENTITY_SPAWN, crate::v5::event::PRE | crate::v5::event::POST);
    let v6_nums = vec![eid as f64, m.b.pos.x, m.b.pos.y, m.b.pos.z];
    if v6 && crate::v5::event::wants(srv, crate::v5::event::kind::ENTITY_SPAWN, crate::v5::event::PRE) {
        let ev = crate::v5::event::Event::pre(crate::v5::event::kind::ENTITY_SPAWN, v6_nums.clone()).with_data(crate::v5::event::mob_type(&m));
        if crate::v5::event::pre(srv, ev).0 {
            return eid;
        }
    }
    let v6_type = if v6 { crate::v5::event::mob_type(&m) } else { String::new() };
    let rider = m.pending_rider.take();
    let ride_on = match m.pending_mount.take() {
        // we.a: o.a(tn.class, aR().b(5, 3, 5), po.b) 의 첫째 → tn.l(true), a(닭) mountEntity
        Some(PendingMount::Nearby) => {
            let bb = m.b.bb.grow(5.0, 3.0, 5.0);
            let pick = srv
                .mobs
                .list
                .iter()
                .find(|o| o.kind == Kind::Chicken && o.alive() && !o.removed && o.riding.is_none() && !srv.mobs.list.iter().any(|r| r.riding == Some(o.eid)) && o.b.bb.intersects(&bb))
                .map(|o| o.eid);
            if let Some(c) = pick.and_then(|e| srv.mobs.list.iter_mut().find(|o| o.eid == e)) {
                if let Extra::Animal(a) = &mut c.x {
                    a.jockey = true;
                }
            }
            pick
        }
        // 새 닭은 좀비보다 먼저 세계에 들어간다 (o.d(닭) 이 좀비 onInitialSpawn 안)
        Some(PendingMount::New(mut c)) => {
            if let Extra::Animal(a) = &mut c.x {
                a.jockey = true;
            }
            let ce = add(srv, *c);
            srv.mobs.list.iter().any(|o| o.eid == ce).then_some(ce)
        }
        None => None,
    };
    srv.mobs.list.push(m);
    if let Some(v) = ride_on {
        mount(srv, eid, v);
    }
    if v6 && crate::v5::event::wants(srv, crate::v5::event::kind::ENTITY_SPAWN, crate::v5::event::POST) {
        crate::v5::event::fire(srv, crate::v5::event::Event::post(crate::v5::event::kind::ENTITY_SPAWN, v6_nums).with_data(v6_type));
    }
    // wc.a(ok, pu): o.d(스켈레톤) 뒤 스켈레톤.a(this) mountEntity
    if let Some(r) = rider {
        let reid = add(srv, *r);
        if srv.mobs.list.iter().any(|m| m.eid == reid) {
            mount(srv, reid, eid);
        }
    }
    eid
}

/// 청크·저장에서 읽은 몹 (spawnEntityInWorld 검사 없음)
pub fn add_loaded(srv: &mut Server, mut m: Mob) -> i32 {
    m.eid = srv.mobs.alloc_eid();
    let eid = m.eid;
    srv.mobs.list.push(m);
    eid
}

/// /summon 비슷한 것: 종류 이름으로 바로 만들기 (명령·시험용)
pub fn summon(srv: &mut Server, kind: Kind, x: f64, y: f64, z: f64) -> i32 {
    let seed = srv.mobs.rng().next_long();
    let mut m = Mob::new(kind, x, y, z, seed);
    let yaw = m.rng.next_float() * 360.0;
    m.place(x, y, z, yaw, 0.0);
    spawn::on_initial_spawn(srv, &mut m);
    add(srv, m)
}

/// ---- sp1165b ---- 1.16 SummonCommand: aqe.a(md, 세계, …) loadEntityRecursive → aqa.f(md) 가 Air 를 읽어 0 → (NBT 없으면) finalizeSpawn
pub fn summon_cmd16(srv: &mut Server, kind: Kind, x: f64, y: f64, z: f64) -> i32 {
    let seed = srv.mobs.rng().next_long();
    let mut m = Mob::new(kind, x, y, z, seed);
    let yaw = m.rng.next_float() * 360.0;
    m.place(x, y, z, yaw, 0.0);
    m.air = 0;
    spawn::on_initial_spawn(srv, &mut m);
    add(srv, m)
}

/// ---- isrv12 ---- `/summon` 1.12 이름의 갈라진 종류 (v1122/names.rs 의 NBT 한 칸) 를 막 만든 몹에 덮는다.
/// 정품 1.12: 허스크 adb·스트레이 ado·위더 스켈레톤 adm(onInitialSpawn → 돌칼만, 갑옷 없음, 공격 4)·좀비 주민 adt
/// ·엘더 가디언 acy(속성)·나귀/노새/좀비말/스켈레톤말 aai/aak/aam/aal (종류 고정, 변종 없음)
pub fn retype_1122(srv: &mut Server, eid: i32, key: &str, v: &crate::nbt::Tag) {
    let n = match v {
        crate::nbt::Tag::Int(n) => *n,
        crate::nbt::Tag::Byte(n) => *n as i32,
        _ => return,
    };
    if !srv.mobs.list.iter().any(|m| m.eid == eid) {
        return;
    }
    // adu.a(ql, ...) onInitialSpawn: setProfession(world.rand.nextInt(6)) — 소환은 초기 스폰 뒤에 종류가 정해져 여기서 뽑는다
    // (apply_var 는 rng 를 안 쓰니 몹을 빌리기 전에 뽑아도 순서가 같다)
    let prof = if (key, n) == ("IsVillager", 1) { Some(srv.mobs.rng().next_int_n(6)) } else { None };
    let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == eid) else { return };
    match (key, n) {
        ("ZombieType", 6) => spawn::apply_var(m, spawn::VAR_HUSK),
        ("IsVillager", 1) => {
            spawn::apply_var(m, spawn::VAR_ZVILLAGER);
            if let (Some(p), Extra::Zombie { profession, .. }) = (prof, &mut m.x) {
                *profession = p;
            }
        }
        ("SkeletonType", 2) => spawn::apply_var(m, spawn::VAR_STRAY),
        ("SkeletonType", 1) => {
            if let Extra::Skeleton { kind, .. } = &mut m.x {
                *kind = crate::mob::SkeletonKind::Wither;
            }
            // adm.a(ql): 돌칼 (갑옷 굴림 없음 — 정품 aat 의 a(ql) 을 덮어씀)
            for e in m.equipment.iter_mut().skip(1) {
                *e = None;
            }
            m.equipment[0] = Some(Item::new(272, 1, 0));
            m.attrs.attack = 4.0;
            m.refresh_size();
        }
        ("Elder", 1) => guardian::set_elder(m, true),
        ("Type", ty) => more2::horse_retype(m, ty),
        _ => {}
    }
    m.meta_dirty = true;
}

/// C02 USE_ENTITY 가 몹을 가리키면 처리하고 true (tick.rs use_entity 맨 앞에서 부른다)
pub fn use_entity(srv: &mut Server, i: usize, target: i32, action: i32) -> bool {
    if !srv.mobs.list.iter().any(|m| m.eid == target) {
        return false;
    }
    living::set_v12(crate::v1122::combat::on(srv)); // ---- s1122 ----
    match action {
        1 => living::player_attack(srv, i, target),
        0 => living::player_interact(srv, i, target),
        _ => {}
    }
    true
}

/// 저장 직전 (server.rs save_all / 청크 내리기 전)
pub fn store_all(srv: &mut Server) {
    crate::tileticks::store_all(srv);
    store::store_all(srv);
    crate::end::store_all(srv);
}

/// 저장 뒤: 청크 NBT 에 넣었던 몹 칸을 다시 뺀다
pub fn after_store(srv: &mut Server) {
    crate::tileticks::after_store(srv);
    store::after_store(srv);
    crate::end::after_store(srv);
}

/// 청크 내리기 뒤: 메모리에서 빠진 청크의 몹은 이미 저장됐으니 목록에서 뺀다
pub fn after_unload(srv: &mut Server) {
    crate::tileticks::after_store(srv);
    store::after_unload(srv);
    crate::end::after_store(srv);
}

/// 접속한 플레이어 i 에게 지금 보이는 몹 다시 보내기 (리스폰 등)
pub fn forget_player(srv: &mut Server, eid: i32) {
    more::forget_player(eid);
    for m in &mut srv.mobs.list {
        m.track.watchers.remove(&eid);
    }
}

pub(crate) fn broadcast_near(srv: &Server, x: f64, z: f64, o: &Out) {
    let (cx, cz) = ((x.floor() as i32) >> 4, (z.floor() as i32) >> 4);
    for p in &srv.players {
        if p.joined && p.sent.contains(&(cx, cz)) {
            p.conn.send_raw(o.0.clone());
        }
    }
}

/// S29 소리 (정품 adm.a(pk, String, float, float) → 범위 16×vol 안 플레이어)
pub(crate) fn sound(srv: &Server, name: &str, x: f64, y: f64, z: f64, vol: f32, pitch: f32) {
    sound_except(srv, None, name, x, y, z, vol, pitch);
}

/// lb.a(wn, String, …) → lx.a(wn, x, y, z, 거리, 차원, gs) sendToAllNearExcept: 플레이어가 낸 소리(wn.a(String, float, float))는
/// 그 플레이어 자신에게는 안 보낸다 (자기 클라가 스스로 낸다). `except` = 뺄 플레이어 eid
pub(crate) fn sound_except(srv: &Server, except: Option<i32>, name: &str, x: f64, y: f64, z: f64, vol: f32, pitch: f32) {
    let mut o = Out::id(0x29);
    o.string(name).i32((x * 8.0) as i32).i32((y * 8.0) as i32).i32((z * 8.0) as i32).f32(vol).u8(((pitch * 63.0) as i32).clamp(0, 255) as u8);
    let range = if vol > 1.0 { 16.0 * vol as f64 } else { 16.0 };
    for p in &srv.players {
        if p.joined && except != Some(p.eid) {
            let (dx, dy, dz) = (p.x - x, p.y - y, p.z - z);
            if dx * dx + dy * dy + dz * dz < range * range {
                p.conn.send_raw(o.0.clone());
            }
        }
    }
}

#[cfg(test)]
mod offset_tests {
    use super::*;

    /// pk.an()/am() 의 엔티티별 정품 값 (탈것 an, 탄 쪽 am)
    #[test]
    fn mounted_and_rider_offsets_match_vanilla() {
        // pk.an = 높이×0.75, wc(거미) = ×0.5
        let horse = Mob::new(Kind::Horse, 0.0, 0.0, 0.0, 1);
        assert!((mounted_offset(&horse) - 1.2).abs() < 1e-6);
        let spider = Mob::new(Kind::Spider, 0.0, 0.0, 0.0, 1);
        assert!((mounted_offset(&spider) - 0.45).abs() < 1e-6);
        // am: wn/we/wa = −0.35, 아기 좀비 0, 박쥐 0.2, 나머지 0
        let z = Mob::new(Kind::Zombie, 0.0, 0.0, 0.0, 1);
        assert_eq!(rider_offset(&z), -0.35);
        let mut baby = Mob::new(Kind::Zombie, 0.0, 0.0, 0.0, 1);
        if let Extra::Zombie { child, .. } = &mut baby.x {
            *child = true;
        }
        assert_eq!(rider_offset(&baby), 0.0);
        let sk = Mob::new(Kind::Skeleton, 0.0, 0.0, 0.0, 1);
        assert_eq!(rider_offset(&sk), -0.35);
        let bat = Mob::new(Kind::Bat, 0.0, 0.0, 0.0, 1);
        assert_eq!(rider_offset(&bat), 0.2);
        let pig = Mob::new(Kind::Pig, 0.0, 0.0, 0.0, 1);
        assert_eq!(rider_offset(&pig), 0.0);
    }
}
