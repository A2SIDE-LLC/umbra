//! ---- mob1165 ---- Umbra 1.16.5 서버 모드에만 있는 1.13~1.16 몹 (정품 1.16.5 디컴파일 대조 — 난독 이름은 client_mappings.txt 로 풂).
//!
//! 종류 하나 = `Kind::M16(N16)`. 1.8.9·1.7.10·1.12.2 서버에선 이름·번호로도 안 찾히고(`kinds::all_here`) 세계에도 안 들어간다(`ver::has_entity`).
//! 와이어: 서버 안 SpawnMob 종류 = 200 + 차례(`net_id`) → v1122 는 그대로 → v1165 가 1.16 등록 이름으로 (`v1165::tables::ent16_of12`).
//! 메타: 서버 안 1.8 꼴 번호 = **1.16 번호 + 8** (23..29, 1.8 공용 칸 0..15 와 안 겹침) → v1122 그대로 → v1165 `meta::new16` 이 1.16 직렬화기로.
//!
//! 대조한 정품 1.16.5 클래스 (공식 이름 / 난독):
//!   EntityType aqe (크기·분류) · DefaultAttributes arm · Attributes arl · AbstractFish azw (+FishMoveControl azw.a · FishSwimGoal azw.b) ·
//!   AbstractSchoolingFish azy · Cod bad · Salmon bar · Pufferfish bap (+PufferfishPuffGoal bap.a) · TropicalFish baw · WaterAnimal bay ·
//!   Dolphin baf (+DolphinMoveControl baf.a) · Turtle bax · Drowned bde (+DrownedMoveControl bde.d · GoToWater bde.c · SwimUp bde.e) ·
//!   Phantom bds (+AttackStrategy bds.c · SweepAttack bds.i · CircleAround bds.e · MoveControl bds.g · AttackPlayerTarget bds.b) ·
//!   Panda bal · Fox bah · Cat bab · Pillager bdt · Ravager bdv · WanderingTrader bfp · TraderLlama bbj · Bee baa · Piglin bes · PiglinBrute bev ·
//!   Hoglin bem · Zoglin bei · Strider bed · Zombie bej (물에 빠져 드라운드로 — bej.eZ/eY) · goal: FloatGoal avp · PanicGoal awp ·
//!   AvoidEntityGoal avd · RandomSwimmingGoal awu · RandomStrollGoal awt · WaterAvoidingRandomStrollGoal axk · LookAtPlayerGoal awd ·
//!   RandomLookAroundGoal aws · BreedGoal avi · FollowParentGoal avu · TemptGoal axf · HurtByTargetGoal axp · NearestAttackableTargetGoal axq.
//! 몹의 Brain(피글린·호글린·주민 1.14)과 일부 goal 은 isrv 의 1.8 작업으로 가깝게 옮겼다 — 표·「미확인」은 docs/lanes/mob1165.md.

use super::ai::{Task, TargetBase};
use super::living::Source;
use super::phys::DVec3;
use super::{dist_sq, Ctx, Ent, Extra, Fx, Kind, Mob};
use crate::nbt::{Compound, Tag};
use crate::proto::{Item, Out};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum N16 {
    Cod,
    Salmon,
    Pufferfish,
    TropicalFish,
    Dolphin,
    Turtle,
    Drowned,
    Phantom,
    Panda,
    Fox,
    Cat,
    Pillager,
    Ravager,
    WanderingTrader,
    TraderLlama,
    Bee,
    Piglin,
    PiglinBrute,
    Hoglin,
    Zoglin,
    Strider,
}

pub const LIST: [N16; 21] = [
    N16::Cod,
    N16::Salmon,
    N16::Pufferfish,
    N16::TropicalFish,
    N16::Dolphin,
    N16::Turtle,
    N16::Drowned,
    N16::Phantom,
    N16::Panda,
    N16::Fox,
    N16::Cat,
    N16::Pillager,
    N16::Ravager,
    N16::WanderingTrader,
    N16::TraderLlama,
    N16::Bee,
    N16::Piglin,
    N16::PiglinBrute,
    N16::Hoglin,
    N16::Zoglin,
    N16::Strider,
];

/// kinds::all_here 가 1.16.5 서버에서 더하는 종류
pub const ALL16: [Kind; 21] = [
    Kind::M16(N16::Cod),
    Kind::M16(N16::Salmon),
    Kind::M16(N16::Pufferfish),
    Kind::M16(N16::TropicalFish),
    Kind::M16(N16::Dolphin),
    Kind::M16(N16::Turtle),
    Kind::M16(N16::Drowned),
    Kind::M16(N16::Phantom),
    Kind::M16(N16::Panda),
    Kind::M16(N16::Fox),
    Kind::M16(N16::Cat),
    Kind::M16(N16::Pillager),
    Kind::M16(N16::Ravager),
    Kind::M16(N16::WanderingTrader),
    Kind::M16(N16::TraderLlama),
    Kind::M16(N16::Bee),
    Kind::M16(N16::Piglin),
    Kind::M16(N16::PiglinBrute),
    Kind::M16(N16::Hoglin),
    Kind::M16(N16::Zoglin),
    Kind::M16(N16::Strider),
];

/// 서버 안 SpawnMob 종류 번호의 시작 (1.8·1.12 번호와 안 겹침 — 1.12 는 120 까지)
pub const NET_FIRST: u8 = 200;

/// aqo MobCategory
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cat {
    Monster,
    Creature,
    WaterCreature,
    WaterAmbient,
}

/// 몸 갈래 (이동·숨 쉬기)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Body16 {
    /// azw 물고기 (물에서만 헤엄, 땅에서 퍼덕)
    Fish,
    /// baf 돌고래 (물에서 헤엄, 숨 4800)
    Dolphin,
    /// bds 팬텀 · baa 벌 (중력 없이 날기)
    Flying,
    /// 땅 몹 (1.8 이동 그대로)
    Ground,
}

pub fn from_net(n: i32) -> Option<N16> {
    let i = n - NET_FIRST as i32;
    (0..LIST.len() as i32).contains(&i).then(|| LIST[i as usize])
}

pub fn by_name(s: &str) -> Option<N16> {
    let s = s.strip_prefix("minecraft:").unwrap_or(s);
    LIST.iter().copied().find(|n| n.name() == s)
}

impl N16 {
    pub fn index(self) -> usize {
        LIST.iter().position(|n| *n == self).unwrap_or(0)
    }
    pub fn net_id(self) -> u8 {
        NET_FIRST + self.index() as u8
    }
    /// 1.16 등록 이름 (minecraft: 뺌)
    pub fn name(self) -> &'static str {
        match self {
            N16::Cod => "cod",
            N16::Salmon => "salmon",
            N16::Pufferfish => "pufferfish",
            N16::TropicalFish => "tropical_fish",
            N16::Dolphin => "dolphin",
            N16::Turtle => "turtle",
            N16::Drowned => "drowned",
            N16::Phantom => "phantom",
            N16::Panda => "panda",
            N16::Fox => "fox",
            N16::Cat => "cat",
            N16::Pillager => "pillager",
            N16::Ravager => "ravager",
            N16::WanderingTrader => "wandering_trader",
            N16::TraderLlama => "trader_llama",
            N16::Bee => "bee",
            N16::Piglin => "piglin",
            N16::PiglinBrute => "piglin_brute",
            N16::Hoglin => "hoglin",
            N16::Zoglin => "zoglin",
            N16::Strider => "strider",
        }
    }
    /// 저장 id (정품 1.16 청크 Entities 의 "id" 와 같은 꼴 — 정품 서버가 그대로 읽는다)
    pub fn save_id(self) -> &'static str {
        match self {
            N16::Cod => "minecraft:cod",
            N16::Salmon => "minecraft:salmon",
            N16::Pufferfish => "minecraft:pufferfish",
            N16::TropicalFish => "minecraft:tropical_fish",
            N16::Dolphin => "minecraft:dolphin",
            N16::Turtle => "minecraft:turtle",
            N16::Drowned => "minecraft:drowned",
            N16::Phantom => "minecraft:phantom",
            N16::Panda => "minecraft:panda",
            N16::Fox => "minecraft:fox",
            N16::Cat => "minecraft:cat",
            N16::Pillager => "minecraft:pillager",
            N16::Ravager => "minecraft:ravager",
            N16::WanderingTrader => "minecraft:wandering_trader",
            N16::TraderLlama => "minecraft:trader_llama",
            N16::Bee => "minecraft:bee",
            N16::Piglin => "minecraft:piglin",
            N16::PiglinBrute => "minecraft:piglin_brute",
            N16::Hoglin => "minecraft:hoglin",
            N16::Zoglin => "minecraft:zoglin",
            N16::Strider => "minecraft:strider",
        }
    }
    /// aqe 등록의 분류 (aqo: a 괴물 b 동물 d 물 동물 e 물 주변 f 기타)
    pub fn cat(self) -> Option<Cat> {
        Some(match self {
            N16::Cod | N16::Salmon | N16::Pufferfish | N16::TropicalFish => Cat::WaterAmbient,
            N16::Dolphin => Cat::WaterCreature,
            N16::Drowned | N16::Phantom | N16::Pillager | N16::Ravager | N16::Piglin | N16::PiglinBrute | N16::Hoglin | N16::Zoglin => Cat::Monster,
            N16::Turtle | N16::Panda | N16::Fox | N16::Cat | N16::WanderingTrader | N16::TraderLlama | N16::Bee | N16::Strider => Cat::Creature,
        })
    }
    pub fn body(self) -> Body16 {
        match self {
            N16::Cod | N16::Salmon | N16::Pufferfish | N16::TropicalFish => Body16::Fish,
            N16::Dolphin => Body16::Dolphin,
            N16::Phantom | N16::Bee => Body16::Flying,
            _ => Body16::Ground,
        }
    }
    /// aqe 의 a(float, float)
    pub fn size(self) -> (f32, f32) {
        match self {
            N16::Cod => (0.5, 0.3),
            N16::Salmon => (0.7, 0.4),
            N16::Pufferfish => (0.7, 0.7),
            N16::TropicalFish => (0.5, 0.4),
            N16::Dolphin => (0.9, 0.6),
            N16::Turtle => (1.2, 0.4),
            N16::Drowned => (0.6, 1.95),
            N16::Phantom => (0.9, 0.5),
            N16::Panda => (1.3, 1.25),
            N16::Fox | N16::Cat => (0.6, 0.7),
            N16::Pillager | N16::Piglin | N16::PiglinBrute | N16::WanderingTrader => (0.6, 1.95),
            N16::Ravager => (1.95, 2.2),
            N16::TraderLlama => (0.9, 1.87),
            N16::Bee => (0.7, 0.6),
            N16::Hoglin | N16::Zoglin => (1.3964844, 1.4),
            N16::Strider => (0.9, 1.7),
        }
    }
    /// arm DefaultAttributes 의 공급자 (aqn.p: 따라가기 16 · 체력 20 · 속도 0.7 · 공격 2 기본값)
    pub fn attrs(self) -> super::kinds::Attrs {
        let mut a = super::kinds::Attrs { max_health: 20.0, follow: 16.0, kb_resist: 0.0, speed: 0.7, attack: 2.0 };
        let f = |v: f32| v as f64;
        match self {
            // azw.m: 체력 3
            N16::Cod | N16::Salmon | N16::Pufferfish | N16::TropicalFish => a.max_health = 3.0,
            // baf.eM: 10 · 1.2F · 3
            N16::Dolphin => {
                a.max_health = 10.0;
                a.speed = f(1.2);
                a.attack = 3.0;
            }
            // bax.eM: 30 · 0.25
            N16::Turtle => {
                a.max_health = 30.0;
                a.speed = 0.25;
            }
            // bej.eS (좀비): 따라가기 35 · 0.23F · 공격 3 · 갑옷 2 (갑옷은 armor_bonus)
            N16::Drowned => {
                a.follow = 35.0;
                a.speed = f(0.23);
                a.attack = 3.0;
            }
            // bdq.eR: 공격 2 (크기 바뀌면 6 + 크기 — bds.eJ)
            N16::Phantom => a.attack = 6.0,
            // bal.eY: 0.15F · 공격 6
            N16::Panda => {
                a.speed = f(0.15);
                a.attack = 6.0;
            }
            // bah.eK: 0.3F · 10 · 따라가기 32 · 공격 2
            N16::Fox => {
                a.speed = f(0.3);
                a.max_health = 10.0;
                a.follow = 32.0;
            }
            // bab.fa: 10 · 0.3F · 3
            N16::Cat => {
                a.max_health = 10.0;
                a.speed = f(0.3);
                a.attack = 3.0;
            }
            // bdt.eK: 0.35F · 24 · 5 · 32
            N16::Pillager => {
                a.speed = f(0.35);
                a.max_health = 24.0;
                a.attack = 5.0;
                a.follow = 32.0;
            }
            // bdv.m: 100 · 0.3 · 넉백 저항 0.75 · 12 · 32 (공격 넉백 1.5 는 mob_attack 이 kb)
            N16::Ravager => {
                a.max_health = 100.0;
                a.speed = 0.3;
                a.kb_resist = 0.75;
                a.attack = 12.0;
                a.follow = 32.0;
            }
            // arm: aqe.aR = aqn.p() 그대로
            N16::WanderingTrader => {}
            // bbe.fw (bbb.fi + 따라가기 40): 체력·속도는 initial_spawn 에서 라마처럼 (bbe.fu 15 + rand)
            N16::TraderLlama => {
                a.max_health = 15.0;
                a.speed = f(0.175);
                a.follow = 40.0;
            }
            // baa.eZ: 10 · 날기 0.6F · 0.3F · 2 · 48
            N16::Bee => {
                a.max_health = 10.0;
                a.speed = f(0.3);
                a.follow = 48.0;
            }
            // bes.eT: 16 · 0.35F · 5
            N16::Piglin => {
                a.max_health = 16.0;
                a.speed = f(0.35);
                a.attack = 5.0;
            }
            // bev.eS: 50 · 0.35F · 7
            N16::PiglinBrute => {
                a.max_health = 50.0;
                a.speed = f(0.35);
                a.attack = 7.0;
            }
            // bem.eK · bei.m: 40 · 0.3F · 넉백 저항 0.6F · 공격 넉백 1 · 6
            N16::Hoglin | N16::Zoglin => {
                a.max_health = 40.0;
                a.speed = f(0.3);
                a.kb_resist = f(0.6);
                a.attack = 6.0;
            }
            // bed.eM: 0.175F · 따라가기 16
            N16::Strider => a.speed = f(0.175),
        }
        a
    }
    /// 눈 높이 (b(aqx, aqb) getStandingEyeHeight 덮어쓰기)
    pub fn eye(self, h: f32) -> f32 {
        match self {
            N16::Cod | N16::Salmon | N16::Pufferfish | N16::TropicalFish => h * 0.65,
            N16::Dolphin => 0.3,
            N16::Phantom => h * 0.35,
            N16::Bee | N16::Cat => h * 0.5,
            // bah: 어른 0.4 · bes/bej: 어른 1.74 · bfe: 1.62 (아기는 eye_height 가 다시)
            N16::Fox => 0.4,
            N16::Piglin | N16::PiglinBrute | N16::Drowned => 1.74,
            N16::WanderingTrader => 1.62,
            _ => h * 0.85,
        }
    }
    pub fn fire_immune(self) -> bool {
        // aqe 등록 c() fireImmune: 조글린 · 스트라이더 (좀비 피글린은 1.8 좀비 피그맨)
        matches!(self, N16::Zoglin | N16::Strider)
    }
    /// 동물 (Animal azz — 번식·나이 칸이 있음)
    pub fn animal(self) -> bool {
        matches!(self, N16::Turtle | N16::Panda | N16::Fox | N16::Cat | N16::Bee | N16::Hoglin | N16::Strider | N16::TraderLlama)
    }
    /// Monster bdq (평화로움에서 사라짐, 빛 검사)
    pub fn monster(self) -> bool {
        matches!(self, N16::Drowned | N16::Pillager | N16::Ravager | N16::Piglin | N16::PiglinBrute | N16::Zoglin)
    }
    /// Enemy bdi (골렘이 노림)
    pub fn enemy(self) -> bool {
        self.monster() || matches!(self, N16::Phantom | N16::Hoglin)
    }
    /// 언데드 (aqq.b) — 강타·치유/피해 물약 뒤집힘 (isrv 는 언데드 판정을 종류로 — 미확인 연결)
    pub fn undead(self) -> bool {
        matches!(self, N16::Drowned | N16::Phantom | N16::Zoglin)
    }
    /// I() getAmbientSound (물 안 갈래는 living_sound 가)
    pub fn ambient(self) -> Option<&'static str> {
        Some(match self {
            N16::Cod => "entity.cod.ambient",
            N16::Salmon => "entity.salmon.ambient",
            N16::Pufferfish => "entity.puffer_fish.ambient",
            N16::TropicalFish => "entity.tropical_fish.ambient",
            N16::Dolphin => "entity.dolphin.ambient",
            N16::Turtle => "entity.turtle.ambient_land",
            N16::Drowned => "entity.drowned.ambient",
            N16::Phantom => "entity.phantom.ambient",
            N16::Panda => "entity.panda.ambient",
            N16::Fox => "entity.fox.ambient",
            N16::Cat => "entity.cat.stray_ambient",
            N16::Pillager => "entity.pillager.ambient",
            N16::Ravager => "entity.ravager.ambient",
            N16::WanderingTrader => "entity.wandering_trader.ambient",
            N16::TraderLlama => "entity.llama.ambient",
            // baa.I: null (윙윙은 클라 소리)
            N16::Bee => return None,
            N16::Piglin => "entity.piglin.ambient",
            N16::PiglinBrute => "entity.piglin_brute.ambient",
            N16::Hoglin => "entity.hoglin.ambient",
            N16::Zoglin => "entity.zoglin.ambient",
            N16::Strider => "entity.strider.ambient",
        })
    }
    pub fn hurt(self) -> &'static str {
        match self {
            N16::Cod => "entity.cod.hurt",
            N16::Salmon => "entity.salmon.hurt",
            N16::Pufferfish => "entity.puffer_fish.hurt",
            N16::TropicalFish => "entity.tropical_fish.hurt",
            N16::Dolphin => "entity.dolphin.hurt",
            N16::Turtle => "entity.turtle.hurt",
            N16::Drowned => "entity.drowned.hurt",
            N16::Phantom => "entity.phantom.hurt",
            N16::Panda => "entity.panda.hurt",
            N16::Fox => "entity.fox.hurt",
            N16::Cat => "entity.cat.hurt",
            N16::Pillager => "entity.pillager.hurt",
            N16::Ravager => "entity.ravager.hurt",
            N16::WanderingTrader => "entity.wandering_trader.hurt",
            N16::TraderLlama => "entity.llama.hurt",
            N16::Bee => "entity.bee.hurt",
            N16::Piglin => "entity.piglin.hurt",
            N16::PiglinBrute => "entity.piglin_brute.hurt",
            N16::Hoglin => "entity.hoglin.hurt",
            N16::Zoglin => "entity.zoglin.hurt",
            N16::Strider => "entity.strider.hurt",
        }
    }
    pub fn death(self) -> &'static str {
        match self {
            N16::Cod => "entity.cod.death",
            N16::Salmon => "entity.salmon.death",
            N16::Pufferfish => "entity.puffer_fish.death",
            N16::TropicalFish => "entity.tropical_fish.death",
            N16::Dolphin => "entity.dolphin.death",
            N16::Turtle => "entity.turtle.death",
            N16::Drowned => "entity.drowned.death",
            N16::Phantom => "entity.phantom.death",
            N16::Panda => "entity.panda.death",
            N16::Fox => "entity.fox.death",
            N16::Cat => "entity.cat.death",
            N16::Pillager => "entity.pillager.death",
            N16::Ravager => "entity.ravager.death",
            N16::WanderingTrader => "entity.wandering_trader.death",
            N16::TraderLlama => "entity.llama.death",
            N16::Bee => "entity.bee.death",
            N16::Piglin => "entity.piglin.death",
            N16::PiglinBrute => "entity.piglin_brute.death",
            N16::Hoglin => "entity.hoglin.death",
            N16::Zoglin => "entity.zoglin.death",
            N16::Strider => "entity.strider.death",
        }
    }
    /// D() getAmbientSoundInterval: bay 물 동물 120, azz 동물 120, 나머지 aqn 80
    pub fn talk_interval(self) -> i32 {
        match self.cat() {
            Some(Cat::WaterAmbient | Cat::WaterCreature | Cat::Creature) => 120,
            _ => 80,
        }
    }
}

// ───────── 몹 상태 ─────────

#[derive(Clone, Debug, Default)]
pub struct State {
    /// azw.b FromBucket (메타 15)
    pub from_bucket: bool,
    /// 열대어 Variant · 여우 Type · 고양이 CatType · 판다 MainGene · 라마 Variant
    pub variant: i32,
    /// 판다 HiddenGene · 고양이 목걸이 색 · 라마 Strength
    pub variant2: i32,
    /// 여우·판다·벌·고양이 깃발 칸 (메타 그대로)
    pub flags: i32,
    /// bap PuffState 0..2 · c (닿아 있는 틱, 0 = 없음) · d (멀어진 틱)
    pub puff: i32,
    pub puff_in: i32,
    pub puff_out: i32,
    /// baf Moistness (2400) · GotFish · TreasurePos
    pub moisture: i32,
    pub got_fish: bool,
    pub treasure: (i32, i32, i32),
    /// bax HomePos · HasEgg · TravelPos · 집 가는 중
    pub home: (i32, i32, i32),
    pub has_egg: bool,
    pub going_home: bool,
    /// ---- raid1165 ---- bax.br LAYING_EGG (메타 18)
    pub laying_egg: bool,
    /// bds Size · AX/AY/AZ (돌 중심) · c 움직일 곳 · bo 공격 단계(false 돌기 true 덮치기) · 돌기 각·반지름·높이·방향 · g.j 속도
    pub size: i32,
    pub anchor: (i32, i32, i32),
    pub move_to: DVec3,
    pub swoop: bool,
    pub circle: (f32, f32, f32, f32),
    pub fly_speed: f32,
    /// bde.d: 물 찾는 중 (searchingForLand 반대 — 「t(boolean)」)
    pub swim_up: bool,
    /// 헤엄 목표 (WaterBoundPathNavigation 대신 곧은 줄 — 정품은 물 길찾기, 열린 물에선 같음)
    pub swim: Option<(DVec3, f64)>,
    /// 습격자 bhc 축하 · 약탈자 bdt 쇠뇌 당김
    pub celebrating: bool,
    pub charging: bool,
    /// 피글린·호글린 ber/bem 좀비화 면역 · TimeInOverworld
    pub immune: bool,
    pub overworld_time: i32,
    /// 벌 AngerTime · 스트라이더 부스트(안 씀) · 추움
    pub anger: i32,
    pub cold: bool,
    /// ---- ai165 ---- 이동 제어가 정한 yya (aqm.aS — 돌고래 baf.a 가 −sin(pitch)×속도, avh 숨 쉬기가 다시 씀)
    pub yya: f32,
    /// ---- ai165 ---- 드라운드 bde.aJ: 지금 물 길찾기(ayl)를 쓰는가 (정품은 길찾기 둘을 바꿔 끼움 — 바뀌면 길을 비움)
    pub water_nav: bool,
    /// bfe 고개 젓기 · bfp DespawnDelay
    pub head_shake: i32,
    pub despawn_delay: i32,
    /// bes/bem/bei IsBaby (Animal 이 아닌 몹의 아기)
    pub baby: bool,
    /// ---- mob1165 ---- 피글린 ayd.N ADMIRING_ITEM 남은 틱 (120 에서 — 왼손에 금괴). 저장 안 함
    pub admire: i32,
    /// ---- raid1165 ---- 벌 baa: bB HivePos · bA FlowerPos · bv TicksSincePollination · bw CannotEnterHiveTicks · bx CropsGrownSincePollination ·
    /// by 벌집 찾기 쉼 · bz 꽃 찾기 쉼 · bu 침 쏜 뒤 틱 · bF 물속 틱 · aqs AngryAt · 꽃가루 먹는 중 · 못 간 벌집(baa.e.d, 3 개) · 맴돌기(가까이까지 날기)
    pub hive: Option<(i32, i32, i32)>,
    pub flower: Option<(i32, i32, i32)>,
    pub bee_poll: i32,
    pub bee_stay_out: i32,
    pub bee_crops: i32,
    pub bee_cd_hive: i32,
    pub bee_cd_flower: i32,
    pub bee_sting_t: i32,
    pub bee_wet: i32,
    pub angry_at: Option<u128>,
    pub bee_pollinating: bool,
    pub bee_blacklist: Vec<(i32, i32, i32)>,
    pub bee_hover: bool,
    /// ---- sp1165b ---- 판다 bal: bp UNHAPPY_COUNTER(메타 16) · bq SNEEZE_COUNTER(17) · br EAT_COUNTER(18) · bo 구르기 틱(저장 안 함)
    pub panda_unhappy: i32,
    pub panda_sneeze: i32,
    pub panda_eat: i32,
    pub panda_roll: i32,
    /// ---- sp1165b ---- bah.bB 여우 웅크림 정도 ×5 (정품 float, 동기 안 함 — 15 = 3.0)
    pub fox_crouch: i32,
    /// ---- sp1165b ---- bah.bD 입에 문 것을 먹기까지 셈 (줍으면 0)
    pub fox_eat: i32,
    /// ---- sp1165b ---- are TamableAnimal.bq orderedToSit (NBT "Sitting") — 메타 앉음 깃발(Animal.sitting)과 따로
    pub sit_order: bool,
    /// ---- sp1165b ---- bab.bv CollarColor (1.16 DyeColor 번호) — None = 기본 빨강 14 (bab.e: bkx.o)
    pub collar: Option<i32>,
    /// ---- audit1165 ---- bfp WanderingTrader 거래 목록 (1.16.5)
    pub trader_trades: crate::trade::VillagerTrades,
}

pub fn extra_for(kind: Kind) -> Option<Extra> {
    let Kind::M16(n) = kind else { return None };
    let s = State { moisture: 2400, fly_speed: 0.1, ..Default::default() };
    Some(if n.animal() { Extra::Animal(super::Animal { m16: s, ..Default::default() }) } else { Extra::M16(Box::new(s)) })
}

pub fn st(m: &Mob) -> Option<&State> {
    match &m.x {
        Extra::M16(s) => Some(&**s),
        Extra::Animal(a) if matches!(m.kind, Kind::M16(_)) => Some(&a.m16),
        _ => None,
    }
}

pub fn st_mut(m: &mut Mob) -> Option<&mut State> {
    let is16 = matches!(m.kind, Kind::M16(_));
    match &mut m.x {
        Extra::M16(s) => Some(&mut **s),
        Extra::Animal(a) if is16 => Some(&mut a.m16),
        _ => None,
    }
}

fn n16(m: &Mob) -> Option<N16> {
    match m.kind {
        Kind::M16(n) => Some(n),
        _ => None,
    }
}

/// Mob::child 갈래 (Animal 이 아닌 아기: 드라운드·피글린·조글린)
pub fn baby(m: &Mob) -> Option<bool> {
    match &m.x {
        Extra::M16(s) => Some(s.baby),
        _ => None,
    }
}

/// Mob::refresh_size 갈래: 팬텀 크기(bds.a(aqx): 너비 (0.9 + 0.2·크기)/0.9 배), 복어 부풀기(bap.s 0.5/0.7/1.0)
pub fn size(m: &Mob) -> Option<(f32, f32)> {
    let n = n16(m)?;
    let s = st(m)?;
    let (w, h) = n.size();
    match n {
        N16::Phantom => {
            let k = (w + 0.2 * s.size as f32) / w;
            Some((w * k, h * k))
        }
        N16::Pufferfish => {
            let k = match s.puff {
                0 => 0.5,
                1 => 0.7,
                _ => 1.0,
            };
            Some((w * k, h * k))
        }
        _ => None,
    }
}

pub fn fire_immune(k: Kind) -> bool {
    matches!(k, Kind::M16(n) if n.fire_immune())
}

/// 낙하 피해 없음: 물고기·돌고래(물), 팬텀·벌(aqh FlyingMob / baa.b(float,float) 빈 덮어쓰기)
pub fn no_fall(k: Kind) -> bool {
    matches!(k, Kind::M16(n) if matches!(n.body(), Body16::Flying))
}

/// 갑옷 기본값 (bej.eS arl.i 2 — 드라운드)
pub fn armor_bonus(m: &Mob) -> f64 {
    if m.kind == Kind::M16(N16::Drowned) {
        2.0
    } else {
        0.0
    }
}

// ───────── 작업 ─────────

#[derive(Clone, Debug)]
pub enum T16 {
    /// azw.b / awu RandomSwimmingGoal (속도, 간격, 고른 자리) — ---- ai165 ---- 물 길찾기(swimnav)로
    Swim { speed: f64, interval: i32, t: Option<DVec3> },
    /// ---- ai165 ---- 드라운드 awt RandomStrollGoal(1.0, 120) — azj.a(10, 7) 를 지금 길찾기(땅 ayi / 물 ayl)의 isStableDestination 로
    Stroll { speed: f64, interval: i32, t: Option<DVec3> },
    /// awp PanicGoal (물고기 1.25) — azj.a(5, 4) 자리로 길찾기
    SwimPanic { speed: f64, t: Option<DVec3> },
    /// avd AvoidEntityGoal (플레이어 8, 걷기 1.6, 뛰기 1.4) — azj.c(16, 7) 로 만든 길
    SwimAvoid { dist: f32, far: f64, near: f64, from: Option<i32>, path: Option<super::path::Path> },
    /// azy avr FollowFlockLeaderGoal (c nextStartTick · b timeToRecalcPath)
    Flock { timer: i32, recalc: i32 },
    /// bap.a PufferfishPuffGoal
    Puff,
    /// avh BreathAirGoal (돌고래)
    Breath,
    /// bde.c 낮에 물 찾아가기 (드라운드)
    GoToWater { t: Option<DVec3> },
    /// bde.e 헤엄쳐 오르기
    SwimUp { done: bool },
    /// bds.c AttackStrategy · bds.i SweepAttack · bds.e CircleAround · bds.b AttackPlayerTarget
    PhantomStrategy { timer: i32 },
    PhantomSweep,
    PhantomCircle,
    PhantomTarget { cooldown: i32 },
    /// 벌·꿀벌 날기 (baa.l BeeWanderGoal — 꽃·벌집 없음)
    BeeWander,
    /// 떠돌이 상인 bfp.a 뒤쫓아 돌아다니기 대신: 사라질 때까지 시간 (DespawnDelay)
    TraderDespawn,
    /// ---- raid1165 ---- 벌 goal (bee.rs)
    Bee(super::bee::BeeTask),
    /// ---- raid1165 ---- 습격자 goal (raid.rs)
    Raid(super::raid::RaidTask),
    /// ---- raid1165 ---- bax.d TurtleLayEggGoal (awj MoveToBlockGoal 꼴 — 움직임·보기 1|2)
    LayEgg(super::turtle::LayEgg),
    /// bax.b TurtleGoHomeGoal (집 해변으로 돌아가기 — 움직임 1)
    TurtleHome(super::turtle::GoHome),
    /// bej.a ZombieAttackTurtleEggGoal / axc RemoveBlockGoal (좀비·드라운드·허스크 알 밟기 — 움직임·보기 1|2)
    TrampleEgg(super::turtle::TrampleEgg),
    /// ---- rest165 ---- bde.b DrownedGoToBeachGoal (beach.rs)
    Beach(super::beach::Beach),
    /// ---- sp1165 ---- 판다·여우·고양이·돌고래 goal (각 파일)
    Panda(super::panda::PandaTask),
    Fox(super::fox::FoxTask),
    CatGift(super::catgift::CatTask),
    DolphinT(super::dolphin::DolphinTask),
}

impl T16 {
    pub fn mutex(&self) -> u32 {
        match self {
            // avv.a.a MOVE = 1 · LOOK = 2 · JUMP = 4 (1.8 비트와 같은 뜻으로)
            T16::Swim { .. } | T16::Stroll { .. } | T16::SwimPanic { .. } | T16::SwimAvoid { .. } | T16::Flock { .. } | T16::GoToWater { .. } | T16::SwimUp { .. } => 1,
            T16::Breath => 3,
            T16::PhantomSweep | T16::PhantomCircle | T16::BeeWander => 1,
            T16::Puff | T16::PhantomStrategy { .. } | T16::PhantomTarget { .. } | T16::TraderDespawn => 0,
            T16::Bee(b) => super::bee::mutex(b),
            T16::Raid(r) => super::raid::mutex(r),
            T16::LayEgg(_) => 1 | 2,
            T16::TurtleHome(_) => 1,
            T16::TrampleEgg(_) => 1 | 2,
            T16::Beach(_) => super::beach::mutex(),
            T16::Panda(x) => super::panda::mutex(x),
            T16::Fox(x) => super::fox::mutex(x),
            T16::CatGift(x) => super::catgift::mutex(x),
            T16::DolphinT(x) => super::dolphin::mutex(x),
        }
    }
}

/// 생성자 o()/m() 의 goal 목록. 다룬 종류면 true
pub fn setup_tasks(m: &mut Mob) -> bool {
    let Some(n) = n16(m) else { return false };
    let wander = |speed: f64, chance: i32| Task::Wander { speed, chance, t: DVec3::ZERO, must: false };
    let watch = |range: f32| Task::Watch { range, chance: 0.02, target: None, time: 0 };
    let idle = || Task::LookIdle { dx: 0.0, dz: 0.0, time: 0 };
    let hurt = |call_help: bool| Task::HurtBy { call_help, seq: 0, t: TargetBase { check_sight: false, unseen: 0 } };
    let players = |check_sight: bool| Task::Nearest { chance: 10, check_sight, spider: false, sheep: false, filter: None, found: None, t: TargetBase { check_sight, unseen: 0 } };
    let nearest_of = |f: fn(&Ent) -> bool, check_sight: bool| Task::Nearest { chance: 10, check_sight, spider: false, sheep: false, filter: Some(f), found: None, t: TargetBase { check_sight, unseen: 0 } };
    let melee = |speed: f64, long: bool| Task::Melee { speed, long_memory: long, only: None, delay: 0, cooldown: 0, last: DVec3::ZERO, spider: false, checked: 0, ticks: 0 };
    let avoid = |what: fn(&Ent) -> bool, dist: f32, far: f64, near: f64| Task::More(super::more::MoreTask::Avoid { what, dist, far, near, from: None, t: DVec3::ZERO, untamed: false });
    // ---- ai165 ---- avr.a(azy): 200 + rand(200) % 20 (예전 (200 + rand(200)) % 20 = 0..19 로 잘못 옮겼었다)
    let flock_start = if matches!(n, N16::Cod | N16::Salmon | N16::TropicalFish) { 200 + m.rng.next_int_n(200) % 20 } else { 0 };
    let (t, g) = (&mut m.tasks, &mut m.targets);
    match n {
        N16::Cod | N16::Salmon | N16::TropicalFish | N16::Pufferfish => {
            // azw.o: 0 awp 1.25 · 2 avd(플레이어 8, 1.6, 1.4) · 4 azw.b (1.0, 40) / azy: 5 avr 무리 / bap: 1 부풀기
            t.add(0, Task::M16(T16::SwimPanic { speed: 1.25, t: None }));
            t.add(2, Task::M16(T16::SwimAvoid { dist: 8.0, far: 1.6, near: 1.4, from: None, path: None }));
            t.add(4, Task::M16(T16::Swim { speed: 1.0, interval: 40, t: None }));
            if n == N16::Pufferfish {
                t.add(1, Task::M16(T16::Puff));
            } else {
                // avr 생성자: c = 200 + rand(200) % 20
                t.add(5, Task::M16(T16::Flock { timer: flock_start, recalc: 0 }));
            }
        }
        N16::Dolphin => {
            // baf.o: 0 avh 숨 · 0 axh(물 피하기 — 안 넣음) · 1 baf.b 보물(다음) · 2 baf.c 플레이어와 헤엄(다음) · 4 awu(1.0, 10) · 4 aws · 5 awd 6 ·
            // 5 avl 뛰기(다음) · 6 awf(1.2, 긴 기억) · 8 baf.d 놀기(다음) · 8 avq 보트 따라가기(다음) · 9 avd(가디언 8, 1.0, 1.0) / 대상 1 axp(가디언)
            t.add(0, Task::M16(T16::Breath));
            t.add(4, Task::M16(T16::Swim { speed: 1.0, interval: 10, t: None }));
            t.add(4, idle());
            t.add(5, watch(6.0));
            t.add(6, melee(1.2, true));
            g.add(1, hurt(false));
        }
        N16::Turtle => {
            // bax.o: 0 bax.f 겁먹기 1.2 · 1 bax.a 번식 · 1 bax.d 알 낳기 · 2 bax.i 해초 유혹 1.1 · 3 bax.c 물로(다음) · 4 bax.b 집 ·
            // 7 bax.j 여행(다음) · 8 awd 8 · 9 bax.h 돌기(1.0, 100)
            t.add(0, Task::Panic { speed: 1.2, t: DVec3::ZERO });
            t.add(1, Task::Mate { speed: 1.0, partner: None, delay: 0 });
            t.add(1, Task::M16(T16::LayEgg(super::turtle::new_task())));
            t.add(2, Task::Tempt { speed: 1.1, item: tempt_item(SEAGRASS_ITEM), player: None, delay: 0, running: false, saved_avoid: false });
            t.add(4, Task::M16(T16::TurtleHome(super::turtle::new_go_home())));
            t.add(8, watch(8.0));
            t.add(9, wander(1.0, 100));
        }
        N16::Drowned => {
            // bde.m: 1 bde.c 물로 1.0 · 2 bde.f 삼지창(Task::Arrow + ranged_ok · bow::mob_trident) · 2 bde.a 근접(1.0, 짧은 기억) · 5 bde.b 바닷가로 · 6 bde.e 오르기 · 7 awt 1.0
            // 대상 1 axp(드라운드, 좀비 피글린 부르기) · 2 플레이어(i: 밤이거나 물속) · 3 주민 · 3 골렘 · 5 아기 거북
            t.add(1, Task::M16(T16::GoToWater { t: None }));
            // bde.f(1.0, 40, 10) awv RangedAttackGoal — 오른손이 삼지창일 때만 (ranged_ok)
            t.add(2, Task::Arrow { speed: 1.0, min: 40, max: 40, range: 10.0, target: None, timer: -1, seen: 0 });
            t.add(2, melee(1.0, false));
            // 4 bej.a 좀비에게서 물려받은 거북알 밟기
            t.add(4, Task::M16(T16::TrampleEgg(super::turtle::new_trample_egg())));
            // ---- rest165 ---- 5 bde.b 바닷가로 (1.0 — awj 찾기 8 · 세로 2)
            t.add(5, Task::M16(T16::Beach(Default::default())));
            t.add(6, Task::M16(T16::SwimUp { done: false }));
            // ---- ai165 ---- 7 awt(1.0) — 1.8 Wander 대신 정품 자리 고르기 (땅 길찾기면 아래가 꽉 찬 블록인 자리만)
            t.add(7, Task::M16(T16::Stroll { speed: 1.0, interval: 120, t: None }));
            // ---- rest165 ---- bej.o (좀비에게서 물려받음): 8 awd(플레이어 8 — 피치 최대 O() = 40) · 8 aws
            t.add(8, watch(8.0));
            t.add(8, idle());
            g.add(1, hurt(true));
            g.add(2, players(true));
            g.add(3, nearest_of(super::ai::is_villager, false));
            g.add(3, nearest_of(super::ai::is_golem, true));
            g.add(5, nearest_of(|e| e.kind == Some(Kind::M16(N16::Turtle)) && e.child, true));
        }
        N16::Phantom => {
            // bds.o: 1 bds.c · 2 bds.i · 3 bds.e / 대상 1 bds.b
            t.add(1, Task::M16(T16::PhantomStrategy { timer: 0 }));
            t.add(2, Task::M16(T16::PhantomSweep));
            t.add(3, Task::M16(T16::PhantomCircle));
            g.add(1, Task::M16(T16::PhantomTarget { cooldown: 20 }));
        }
        N16::Panda => {
            // bal.o: 0 avp · 2 bal.i 겁먹기 2.0 · 2 bal.d 번식 1.0 · 3 bal.b 근접(1.2, 긴) · 4 axf 대나무 유혹 · 6 avd(플레이어·괴물 — 겁쟁이만, 다음) ·
            // 7 bal.k 앉기(다음) · 8 bal.f 눕기(다음) · 8 bal.l 재채기(다음) · 9 awd · 10 aws · 12 bal.j 구르기(다음) · 13 avu 1.25 · 14 axk 1.0 / 대상 1 bal.e(axp)
            t.add(0, Task::Swim);
            t.add(2, Task::Panic { speed: 2.0, t: DVec3::ZERO });
            t.add(2, Task::Mate { speed: 1.0, partner: None, delay: 0 });
            t.add(3, melee(1.2, true));
            t.add(4, Task::Tempt { speed: 1.0, item: tempt_item(BAMBOO_ITEM), player: None, delay: 0, running: false, saved_avoid: false });
            t.add(9, watch(6.0));
            t.add(10, idle());
            t.add(13, Task::FollowParent { speed: 1.25, parent: None, delay: 0 });
            t.add(14, wander(1.0, 120));
            g.add(1, hurt(false));
        }
        N16::Fox => {
            // bah.o (줄임): 0 bah.g 뜨기 · 2 bah.n 겁먹기 2.2 · 3 bah.e 번식 · 4 avd(플레이어 16 · 늑대 8 · 북극곰 8) · 7 bah.l 근접(1.2) ·
            // 8 bah.h 따라가기 1.25 · 11 axk 1.0 · 12 bah.j 보기 24 · 13 bah.r 둘러보기 / 대상 (닭·토끼·물고기·아기 거북 — 다음)
            t.add(0, Task::Swim);
            t.add(2, Task::Panic { speed: 2.2, t: DVec3::ZERO });
            t.add(3, Task::Mate { speed: 1.0, partner: None, delay: 0 });
            // ---- sp1165b ---- bah.o 술어: 플레이어 = bv (!웅크림 bx · aqd.e 창작/관전 아님) · 늑대 = 안 길듦(!eK) · 북극곰 8
            t.add(4, avoid(super::fox::avoids_player, 16.0, 1.6, 1.4));
            t.add(4, avoid(super::fox::avoids_wolf, 8.0, 1.6, 1.4));
            t.add(4, avoid(super::fox::avoids_bear, 8.0, 1.6, 1.4));
            t.add(7, melee(1.2, true));
            t.add(8, Task::FollowParent { speed: 1.25, parent: None, delay: 0 });
            t.add(11, wander(1.0, 120));
            t.add(12, watch(24.0));
            t.add(13, idle());
            g.add(1, hurt(false));
            g.add(4, nearest_of(|e| matches!(e.kind, Some(Kind::Chicken | Kind::Rabbit)), false));
        }
        N16::Cat => {
            // bab.o: 1 avp · 1 axb 앉기 · 2 bab.b 주인과 눕기(다음) · 3 유혹 · 5 avj 침대(다음) · 6 avt 주인 따라가기(다음) · 7 avk 상자(다음) ·
            // 8 awb 뛰어 덮치기 0.3 · 9 awm 오실롯 공격 · 10 avi 번식 0.8 · 11 axk 0.8 · 12 awd 10 / 대상 1 토끼 · 1 아기 거북
            t.add(1, Task::Swim);
            t.add(3, Task::Tempt { speed: 0.6, item: 349, player: None, delay: 0, running: false, saved_avoid: false });
            t.add(8, Task::Leap { vy: 0.3, target: None });
            t.add(9, melee(1.0, true));
            t.add(10, Task::Mate { speed: 0.8, partner: None, delay: 0 });
            t.add(11, wander(0.8, 120));
            t.add(12, watch(10.0));
            g.add(1, nearest_of(|e| e.kind == Some(Kind::Rabbit), false));
            g.add(1, nearest_of(|e| e.kind == Some(Kind::M16(N16::Turtle)) && e.child, false));
        }
        N16::Pillager => {
            // bdt.o: 0 avp · 2 bhc.a(습격 — 다음) · 3 awx 쇠뇌(1.0, 8) — isrv 활 작업(sa)으로 · 8 awt 0.6 · 9 awd 15 · 10 awd(몹) 15
            // 대상 1 axp(습격자) · 2 플레이어 · 3 주민(AbstractVillager — 안 보여도) · 3 골렘
            t.add(0, Task::Swim);
            t.add(3, Task::Arrow { speed: 1.0, min: 20, max: 20, range: 8.0, target: None, timer: -1, seen: 0 });
            t.add(8, wander(0.6, 120));
            t.add(9, watch(15.0));
            g.add(1, hurt(true));
            g.add(2, players(true));
            g.add(3, nearest_of(super::ai::is_villager, false));
            g.add(3, nearest_of(super::ai::is_golem, true));
        }
        N16::Ravager => {
            // bdv.o: 0 avp · 4 bdv.a 근접(1.0, 긴 — 이빨 범위 넓음) · 5 axk 0.4 · 6 awd 6 · 10 awd(몹) 8 / 대상 2 axp(습격자) · 3 플레이어 · 4 주민 · 4 골렘
            t.add(0, Task::Swim);
            t.add(4, melee(1.0, true));
            t.add(5, wander(0.4, 120));
            t.add(6, watch(6.0));
            g.add(2, hurt(true));
            g.add(3, players(true));
            g.add(4, nearest_of(super::ai::is_villager, true));
            g.add(4, nearest_of(super::ai::is_golem, true));
        }
        N16::WanderingTrader => {
            // bfp.o: 0 avp · 0 투명 물약/우유(다음) · 1 axg 거래 보기(다음) · 1 avd(좀비 8·소환사 12·변명자 8·벡스 8·약탈자 15·환술사 12·조글린 10, 0.5) ·
            // 1 awp 0.5 · 1 awe 거래 보기 · 2 bfp.a 떠돌기 목표 · 4 awk 0.35 · 8 axk 0.35 · 9 avy · 10 awd
            t.add(0, Task::Swim);
            t.add(1, avoid(|e| matches!(e.kind, Some(Kind::Zombie | Kind::Vindicator | Kind::Vex)), 8.0, 0.5, 0.5));
            t.add(1, avoid(|e| matches!(e.kind, Some(Kind::Evoker | Kind::Illusioner)), 12.0, 0.5, 0.5));
            t.add(1, avoid(|e| e.kind == Some(Kind::M16(N16::Pillager)), 15.0, 0.5, 0.5));
            t.add(1, avoid(|e| e.kind == Some(Kind::M16(N16::Zoglin)), 10.0, 0.5, 0.5));
            t.add(1, Task::Panic { speed: 0.5, t: DVec3::ZERO });
            t.add(8, wander(0.35, 120));
            t.add(10, watch(8.0));
            t.add(0, Task::M16(T16::TraderDespawn));
        }
        N16::TraderLlama => {
            // bbj (bbe 라마): 0 avp · 3 xy 1.2 · 5 따라가기 · 6 axk 0.7 · 7 awd 6 · 8 aws (bbj.a 상인 지키기 — 다음)
            t.add(0, Task::Swim);
            t.add(3, Task::Panic { speed: 1.2, t: DVec3::ZERO });
            t.add(5, Task::FollowParent { speed: 1.0, parent: None, delay: 0 });
            t.add(6, wander(0.7, 120));
            t.add(7, watch(6.0));
            t.add(8, idle());
            g.add(1, hurt(false));
        }
        N16::Bee => super::bee::setup(m),
        N16::Piglin | N16::PiglinBrute => {
            // bet/bew Brain: 맞으면 노림 · 금 갑옷 없는 플레이어 노림(피글린) · 근접/쇠뇌 — isrv 작업으로 가깝게 (물물교환·춤·호글린 사냥 — 다음)
            t.add(0, Task::Swim);
            t.add(2, melee(1.0, true));
            t.add(7, wander(0.6, 120));
            t.add(8, watch(8.0));
            g.add(1, hurt(true));
            if n == N16::Piglin {
                g.add(2, nearest_of(|e| e.player && !e.gold_armor, true));
            } else {
                g.add(2, players(true));
            }
        }
        N16::Hoglin | N16::Zoglin => {
            // ben HoglinAi / bei Zoglin Brain: 근접 · 플레이어(조글린은 모두) · 맞으면 — 겁먹기(뒤틀린 균) 은 다음
            t.add(0, Task::Swim);
            t.add(2, melee(1.0, true));
            t.add(6, wander(0.4, 120));
            t.add(8, watch(8.0));
            g.add(1, hurt(n == N16::Hoglin));
            if n == N16::Zoglin {
                g.add(2, nearest_of(|e| e.kind != Some(Kind::M16(N16::Zoglin)) && !matches!(e.kind, Some(Kind::Creeper)), true));
            } else {
                g.add(2, players(true));
            }
        }
        N16::Strider => {
            // bed.o: 1 bed.c(용암으로 — 다음) · 2 avi 번식 · 3 유혹(뒤틀린 균) · 5 avu 1.1 · 7 awt 1.0 · 8 awd 8 · 8 aws · 9 awd(스트라이더)
            t.add(2, Task::Mate { speed: 1.0, partner: None, delay: 0 });
            t.add(5, Task::FollowParent { speed: 1.1, parent: None, delay: 0 });
            t.add(7, wander(1.0, 60));
            t.add(8, watch(8.0));
            t.add(8, idle());
        }
    }
    // ---- sp1165 ---- 정품 goal 더하기 (1.16.5 서버만 — n16 이 1.16.5 에서만 생김)
    match n {
        N16::Panda => super::panda::setup(m),
        N16::Fox => super::fox::setup(m),
        N16::Cat => super::catgift::setup(m),
        N16::Dolphin => super::dolphin::setup(m),
        _ => {}
    }
    true
}

/// ---- mob1165 ---- Task::Arrow 를 써도 되나: 드라운드 bde.f.a() 는 오른손(dD)이 삼지창일 때만. 다른 몹은 늘 참
pub fn ranged_ok(m: &Mob) -> bool {
    if m.kind != Kind::M16(N16::Drowned) {
        return true;
    }
    let tid = crate::flat::item_named("trident").map(|x| x.id as i16);
    tid.is_some() && m.equipment[0].as_ref().map(|i| i.id) == tid
}

/// 해초·대나무 아이템 번호 (isflat 확장 아이템 — 없으면 −1 로 아무것도 안 따름)
const SEAGRASS_ITEM: i16 = -2;
const BAMBOO_ITEM: i16 = -3;

/// isFood (번식 먹이): 거북 bax 해초 · 판다 bal 대나무 · 여우 bah 달콤한 열매 · 고양이 bab 날대구·날연어 (1.8 생선 349) ·
/// 벌 baa 꽃 태그(민들레 37·꽃 38 — 확장 꽃은 이름) · 호글린 bem 진홍 균 · 스트라이더 bed 뒤틀린 균 · 상인 라마 bbe 건초(170)
pub fn breed_item(n: N16, id: i16) -> bool {
    let named = |name: &str| crate::flat::item_named(name).is_some_and(|x| x.id as i16 == id);
    match n {
        N16::Turtle => named("seagrass"),
        N16::Panda => named("bamboo"),
        N16::Fox => named("sweet_berries"),
        N16::Cat => id == 349,
        N16::Bee => matches!(id, 37 | 38 | 175) || ["cornflower", "lily_of_the_valley", "wither_rose"].iter().any(|f| named(f)),
        N16::Hoglin => named("crimson_fungus"),
        N16::Strider => named("warped_fungus"),
        N16::TraderLlama => id == 170,
        _ => false,
    }
}

/// Tempt 의 확장 아이템 자리 (−2 해초, −3 대나무) → 지금 서버 번호
pub fn tempt_item(id: i16) -> i16 {
    let name = match id {
        SEAGRASS_ITEM => "seagrass",
        BAMBOO_ITEM => "bamboo",
        _ => return id,
    };
    crate::flat::item_named(name).map(|x| x.id as i16).unwrap_or(-1)
}

/// 겉세계 바다 높이 (1.16 noise_settings overworld sea_level 63 · 네더 32)
fn sea(c: &Ctx) -> i32 {
    if c.w.dim == -1 {
        32
    } else {
        63
    }
}

/// 높이표 (MOTION_BLOCKING 대신 isrv 청크 높이표)
fn top(c: &Ctx, x: i32, z: i32) -> i32 {
    c.w.chunks.get(&(x >> 4, z >> 4)).map(|ch| ch.height[(((z & 15) << 4) | (x & 15)) as usize]).unwrap_or(64)
}

fn is_water(c: &Ctx, x: i32, y: i32, z: i32) -> bool {
    matches!(c.block(x, y, z) >> 4, 8 | 9)
}

fn bpos(v: DVec3) -> (i32, i32, i32) {
    (v.x.floor() as i32, v.y.floor() as i32, v.z.floor() as i32)
}

/// azj.a / BehaviorUtils.getRandomSwimmablePos(mob, xz, y): 물 칸 중 길 무게(물 = 0) 를 넘는 자리 — 10 번 굴림
fn random_swim(m: &mut Mob, c: &Ctx, xz: i32, y: i32, away: Option<DVec3>) -> Option<DVec3> {
    let (bx, by, bz) = bpos(m.b.pos);
    for _ in 0..10 {
        let dx = m.rng.next_int_n(2 * xz + 1) - xz;
        let dy = m.rng.next_int_n(2 * y + 1) - y;
        let dz = m.rng.next_int_n(2 * xz + 1) - xz;
        if let Some(a) = away {
            if (dx as f64) * a.x + (dz as f64) * a.z < 0.0 {
                continue;
            }
        }
        let (x, yy, z) = (bx + dx, by + dy, bz + dz);
        if is_water(c, x, yy, z) {
            return Some(DVec3::new(x as f64 + 0.5, yy as f64, z as f64 + 0.5));
        }
    }
    None
}

/// ---- ai165 ---- 1.16 물 길찾기(ayl WaterBoundPathNavigation)를 쓰는 몹이면 그 몸 정보: 물고기(azw)·돌고래(baf, 수면 뚫기)는 늘,
/// 드라운드(bde)는 bde.aJ 가 물 길찾기를 끼웠을 때. 물 malus 는 bay·bde 생성자의 0
pub fn water_spec(m: &Mob, c: &Ctx) -> Option<super::swimnav::Spec> {
    let _ = c;
    let n = n16(m)?;
    let ok = match n.body() {
        Body16::Fish | Body16::Dolphin => true,
        _ => n == N16::Drowned && st(m).is_some_and(|s| s.water_nav),
    };
    ok.then(|| super::swimnav::Spec { width: m.b.width, height: m.b.height, water_malus: 0.0, breach: n == N16::Dolphin, follow: m.attrs.follow as f32 })
}

/// ---- ai165 ---- azy AbstractSchoolingFish 무리: b 대장 · c 무리 크기 (처음 1) · eq() 최대 8.
/// 정품은 물고기 필드 — isrv 는 몹 하나씩 돌아 남의 필드를 못 바꾸니 eid 표로 둔다 (eid 는 서버 안에서 하나)
pub mod school {
    use super::{Ctx, Mob};
    use std::cell::RefCell;
    use std::collections::HashMap;

    pub const MAX: i32 = 8;

    thread_local! {
        /// 따르는 물고기 → 대장
        static LEADER: RefCell<HashMap<i32, i32>> = RefCell::new(HashMap::new());
        /// 대장 → 무리 크기 c (없으면 1)
        static SIZE: RefCell<HashMap<i32, i32>> = RefCell::new(HashMap::new());
    }

    pub fn leader(eid: i32) -> Option<i32> {
        LEADER.with(|l| l.borrow().get(&eid).copied())
    }
    pub fn size(eid: i32) -> i32 {
        SIZE.with(|s| s.borrow().get(&eid).copied().unwrap_or(1))
    }
    fn set_size(eid: i32, n: i32) {
        SIZE.with(|s| {
            // 1 이하는 표에서 뺌 (지워진 대장에 stopFollowing 이 와도 쌓이지 않게)
            if n <= 1 {
                s.borrow_mut().remove(&eid);
            } else {
                s.borrow_mut().insert(eid, n);
            }
        });
    }
    /// azy.eO isFollower: 대장이 있고 살아 있음
    pub fn is_follower(eid: i32, c: &Ctx) -> bool {
        leader(eid).is_some_and(|l| c.ent(l).is_some_and(|e| e.alive))
    }
    /// azy.eR hasFollowers: c > 1
    pub fn has_followers(eid: i32) -> bool {
        size(eid) > 1
    }
    /// azy.eQ canBeFollowed: 따르는 게 있고 c < 8
    pub fn can_be_followed(eid: i32) -> bool {
        has_followers(eid) && size(eid) < MAX
    }
    /// azy.a(azy) startFollowing: b = 대장, 대장 c++
    fn start_following(eid: i32, l: i32) {
        LEADER.with(|m| m.borrow_mut().insert(eid, l));
        set_size(l, size(l) + 1);
    }
    /// azy.eP stopFollowing: 대장 c−−, b = null
    pub fn stop_following(eid: i32) {
        if let Some(l) = LEADER.with(|m| m.borrow_mut().remove(&eid)) {
            set_size(l, size(l) - 1);
        }
    }
    /// avr.a 뒤쪽: 상자 8 안 같은 종류(getClass) 중 (따를 수 있거나 아직 안 따르는) 것들 — 그중 따를 수 있는 것 하나(findAny = 처음),
    /// 없으면 자기가 대장. 대장.a(stream): 아직 안 따르는 것을 (8 − c) 개까지 자른 뒤(limit) 자기 아닌 것만 붙임
    pub fn gather(m: &Mob, c: &Ctx) {
        let bb = m.b.bb.grow(8.0, 8.0, 8.0);
        let list: Vec<i32> = c
            .ents
            .iter()
            .filter(|e| !e.player && e.kind == Some(m.kind) && e.alive && bb.intersects(&e.bb))
            .filter(|e| can_be_followed(e.eid) || !is_follower(e.eid, c))
            .map(|e| e.eid)
            .collect();
        // getEntitiesOfClass 는 자기도 넣는다 (c.ents 에 자기가 없으면 더함)
        let mut list = list;
        if !list.contains(&m.eid) {
            list.insert(0, m.eid);
        }
        let l = list.iter().copied().find(|&e| can_be_followed(e)).unwrap_or(m.eid);
        let room = (MAX - size(l)).max(0) as usize;
        let add: Vec<i32> = list.iter().copied().filter(|&e| !is_follower(e, c)).take(room).filter(|&e| e != l).collect();
        for e in add {
            start_following(e, l);
        }
    }
    /// azy.j tick: 따르는 게 있고 rand(200) == 1 이면 상자 8 안 같은 종류가 1 이하일 때 c = 1
    pub fn tick(m: &mut Mob, c: &Ctx) {
        if has_followers(m.eid) && m.rng.next_int_n(200) == 1 {
            let bb = m.b.bb.grow(8.0, 8.0, 8.0);
            let n = c.ents.iter().filter(|e| !e.player && e.kind == Some(m.kind) && e.eid != m.eid && bb.intersects(&e.bb)).count() + 1;
            if n <= 1 {
                set_size(m.eid, 1);
            }
        }
    }
    #[cfg(test)]
    pub fn clear() {
        LEADER.with(|m| m.borrow_mut().clear());
        SIZE.with(|s| s.borrow_mut().clear());
    }
    /// 없어진 몹 정리 (track.rs 가 지울 때). 정품은 필드라 같이 사라짐 — 따르던 것의 대장 c 는 그대로라 위 tick 이 되돌림.
    /// 대장이 지워지면 따르던 것은 is_follower 가 거짓(대장이 c.ents 에 없음) → avr.d stopFollowing 이 표를 지움
    pub fn forget(eid: i32) {
        LEADER.with(|m| m.borrow_mut().remove(&eid));
        SIZE.with(|s| s.borrow_mut().remove(&eid));
    }
}

fn set_swim(m: &mut Mob, t: Option<DVec3>, speed: f64) {
    if let Some(s) = st_mut(m) {
        s.swim = t.map(|t| (t, speed));
    }
}

fn swimming(m: &Mob) -> bool {
    st(m).is_some_and(|s| s.swim.is_some())
}

/// 물에서 헤엄치는 몸인가 (물고기·돌고래 늘, 드라운드는 물속에서 대상이 물속이거나 오르는 중일 때 — bde.eW)
fn water_body(m: &Mob, c: &Ctx) -> bool {
    match n16(m).map(|n| n.body()) {
        Some(Body16::Fish | Body16::Dolphin) => true,
        _ if m.kind == Kind::M16(N16::Drowned) => m.b.in_water && drowned_swims(m, c),
        _ => false,
    }
}

/// ---- ai165 ---- bde.eO closeToNextPos: 길 목표 칸(cxd.m)까지 거리² < 4
fn drowned_close_to_next(m: &Mob) -> bool {
    if m.nav.path.is_none() {
        return false;
    }
    m.nav.wn.target.is_some_and(|(x, y, z)| dist_sq(m.b.pos, DVec3::new(x as f64, y as f64, z as f64)) < 4.0)
}

/// bde.eW: 오르는 중이거나 대상이 물속
fn drowned_swims(m: &Mob, c: &Ctx) -> bool {
    st(m).is_some_and(|s| s.swim_up) || m.attack_target.and_then(|t| c.ent(t)).is_some_and(|t| ent_in_water(c, t))
}

fn ent_in_water(c: &Ctx, e: &Ent) -> bool {
    is_water(c, e.pos.x.floor() as i32, (e.pos.y + 0.1).floor() as i32, e.pos.z.floor() as i32)
}

pub fn should(t: &mut T16, m: &mut Mob, c: &Ctx, _fx: &mut Vec<Fx>) -> bool {
    match t {
        T16::Swim { interval, t, .. } => {
            // ---- ai165 ---- azw.b.a: 물고기는 eL() (azy: 무리를 따르지 않을 때만) 먼저 · awt.a: noActionTime(isrv entity_age) ≥ 100 이면 안 함,
            // rand(interval) == 0, awu.g 자리 (물 칸 — 못 찾으면 안 함). 정품엔 「물속이어야」 조건이 없다 (밖이면 길이 안 만들어져 곧 끝남)
            if school::is_follower(m.eid, c) {
                return false;
            }
            if m.entity_age >= 100 {
                return false;
            }
            if m.rng.next_int_n((*interval).max(1)) != 0 {
                return false;
            }
            *t = super::swimnav::random_swim_pos(m, c, 10, 7);
            t.is_some()
        }
        T16::Stroll { interval, t, .. } => {
            // awt.a: noActionTime ≥ 100 이면 안 함 · rand(interval) == 0 · awt.g = azj.a(10, 7)
            if m.entity_age >= 100 {
                return false;
            }
            if m.rng.next_int_n((*interval).max(1)) != 0 {
                return false;
            }
            *t = super::swimnav::random_pos(m, c, 10, 7, None, std::f64::consts::FRAC_PI_2);
            t.is_some()
        }
        T16::SwimPanic { t, .. } => {
            // awp.a: 맞은 적(lastHurtByMob)도 불도 없으면 안 함 · azj.a(5, 4) (불일 때 물 찾기 awp.a(brc, aqa, 5, 4) 는 물 몹이라 뺌 — 미확인)
            if m.revenge.is_none() && m.fire <= 0 {
                return false;
            }
            *t = super::swimnav::random_pos(m, c, 5, 4, None, std::f64::consts::FRAC_PI_2);
            t.is_some()
        }
        T16::SwimAvoid { dist, from, path, .. } => {
            // avd.a: 상자(dist, 3, dist) 안 가장 가까운 플레이어 (관전 아님 — 창작도 피함, azg: 거리 dist(웅크리면 ×0.8)·보여야 함)
            let d = *dist as f64;
            let bb = m.b.bb.grow(d, 3.0, d);
            let mut near: Option<(f64, Ent)> = None;
            for e in c.ents.iter().filter(|e| e.player && e.alive && bb.intersects(&e.bb)) {
                let r = (d * if e.sneaking { 0.8 } else { 1.0 }).max(2.0);
                let d2 = dist_sq(e.pos, m.b.pos);
                if d2 > r * r {
                    continue;
                }
                if near.as_ref().is_none_or(|(b, _)| d2 < *b) {
                    near = Some((d2, e.clone()));
                }
            }
            let Some((d2, e)) = near else { return false };
            if !m.can_see(c, &e) {
                return false;
            }
            // azj.c(16, 7, 피할 것 자리): 몹 − 그것 방향 ± 90°
            let away = DVec3::new(m.b.pos.x - e.pos.x, m.b.pos.y - e.pos.y, m.b.pos.z - e.pos.z);
            let Some(p) = super::swimnav::random_pos(m, c, 16, 7, Some(away), std::f64::consts::FRAC_PI_2) else { return false };
            if dist_sq(e.pos, p) < d2 {
                return false;
            }
            *from = Some(e.eid);
            *path = water_spec(m, c).and_then(|sp| super::swimnav::create_path(m, c, sp, (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32), 0));
            path.is_some()
        }
        T16::Flock { timer, .. } => {
            // ---- ai165 ---- avr.a 그대로: 따르는 물고기가 있으면 안 함 · 따르는 중이면 함 · 쉼(c) 끝나면 상자 8 안 같은 종류 중
            // 따를 수 있는 대장(eQ: 무리 있고 최대 8 미만)을 찾거나 자기가 대장이 되어, 아직 안 따르는 것들을 붙인다
            if school::has_followers(m.eid) {
                return false;
            }
            if school::is_follower(m.eid, c) {
                return true;
            }
            if *timer > 0 {
                *timer -= 1;
                return false;
            }
            *timer = 200 + m.rng.next_int_n(200) % 20;
            school::gather(m, c);
            school::is_follower(m.eid, c)
        }
        T16::Puff => puff_near(m, c),
        T16::Breath => m.air < 140,
        T16::GoToWater { t } => {
            // bde.c.a: 낮이고 물 밖 — 20·8·20 안 물 칸
            // ---- rest165 ---- isDay 는 brx.M (고정 시간 차원은 늘 거짓) — Ctx::is_day16
            if !c.is_day16() || m.b.in_water {
                return false;
            }
            let (bx, by, bz) = bpos(m.b.pos);
            for _ in 0..10 {
                let (x, y, z) = (bx + m.rng.next_int_n(20) - 10, by + 2 - m.rng.next_int_n(8), bz + m.rng.next_int_n(20) - 10);
                if is_water(c, x, y, z) {
                    // ---- ai165 ---- dcn.c(fx) atBottomCenterOf (+0.5, 0, +0.5)
                    *t = Some(DVec3::new(x as f64 + 0.5, y as f64, z as f64 + 0.5));
                    return true;
                }
            }
            false
        }
        T16::SwimUp { .. } => !c.is_day16() && m.b.in_water && m.b.pos.y < (sea(c) - 2) as f64,
        T16::PhantomStrategy { .. } => phantom_target_ok(m, c),
        T16::PhantomSweep => m.attack_target.is_some() && st(m).is_some_and(|s| s.swoop),
        T16::PhantomCircle => m.attack_target.is_none() || st(m).is_some_and(|s| !s.swoop),
        T16::PhantomTarget { cooldown } => {
            if *cooldown > 0 {
                *cooldown -= 1;
                return false;
            }
            *cooldown = 60;
            // bds.b: 16·64·16 안 플레이어를 높은 것부터, a(플레이어, azg.a) 맞을 수 있는 것
            let bb = m.b.bb.grow(16.0, 64.0, 16.0);
            let mut ps: Vec<&Ent> = c.ents.iter().filter(|e| e.player && e.alive && !e.invulnerable && bb.intersects(&e.bb)).collect();
            ps.sort_by(|a, b| b.pos.y.total_cmp(&a.pos.y));
            if let Some(p) = ps.first() {
                m.attack_target = Some(p.eid);
                return true;
            }
            false
        }
        T16::BeeWander => m.rng.next_int_n(10) == 0 && !swimming(m),
        T16::TraderDespawn => true,
        T16::Bee(b) => super::bee::should(b, m, c, _fx),
        T16::Panda(x) => super::panda::should(x, m, c, _fx),
        T16::Fox(x) => super::fox::should(x, m, c, _fx),
        T16::CatGift(x) => super::catgift::should(x, m, c, _fx),
        T16::DolphinT(x) => super::dolphin::should(x, m, c, _fx),
        T16::Raid(r) => super::raid::should(r, m, c, _fx),
        T16::LayEgg(t) => super::turtle::should(t, m, c),
        T16::TurtleHome(t) => super::turtle::go_home_should(t, m),
        T16::TrampleEgg(t) => super::turtle::trample_should(t, m, c),
        T16::Beach(t) => super::beach::should(t, m, c, sea(c)),
    }
}

fn phantom_target_ok(m: &Mob, c: &Ctx) -> bool {
    m.attack_target.and_then(|t| c.ent(t)).is_some_and(|t| t.alive && !t.invulnerable)
}

pub fn cont(t: &mut T16, m: &mut Mob, c: &Ctx) -> bool {
    match t {
        // ---- ai165 ---- awt.b · awp.b · avd.b: !navigation.isDone()
        T16::Swim { .. } | T16::Stroll { .. } | T16::SwimPanic { .. } | T16::SwimAvoid { .. } | T16::GoToWater { .. } => !m.nav.no_path(),
        // avr.b: 따르는 중이고 대장과 11 칸 안 (azy.eS)
        T16::Flock { .. } => school::is_follower(m.eid, c) && school::leader(m.eid).and_then(|l| c.ent(l)).is_some_and(|l| dist_sq(l.pos, m.b.pos) <= 121.0),
        T16::Puff => puff_near(m, c),
        // avh.b = avh.a
        T16::Breath => m.air < 140,
        T16::SwimUp { done } => !*done && !c.is_day16() && m.b.in_water && m.b.pos.y < (sea(c) - 2) as f64,
        T16::PhantomStrategy { .. } => phantom_target_ok(m, c),
        T16::PhantomSweep => phantom_target_ok(m, c) && st(m).is_some_and(|s| s.swoop),
        T16::PhantomCircle => m.attack_target.is_none() || st(m).is_some_and(|s| !s.swoop),
        T16::PhantomTarget { .. } => phantom_target_ok(m, c),
        T16::BeeWander => swimming(m),
        T16::TraderDespawn => true,
        T16::Bee(b) => super::bee::cont(b, m, c),
        T16::Panda(x) => super::panda::cont(x, m, c),
        T16::Fox(x) => super::fox::cont(x, m, c),
        T16::CatGift(x) => super::catgift::cont(x, m, c),
        T16::DolphinT(x) => super::dolphin::cont(x, m, c),
        T16::Raid(r) => super::raid::cont(r, m, c),
        T16::LayEgg(t) => super::turtle::cont(t, m, c),
        T16::TurtleHome(t) => super::turtle::go_home_cont(t, m),
        T16::TrampleEgg(t) => super::turtle::trample_cont(t, c),
        T16::Beach(t) => super::beach::cont(t, c),
    }
}

pub fn start(t: &mut T16, m: &mut Mob, c: &Ctx, _fx: &mut Vec<Fx>) {
    match t {
        // ---- ai165 ---- awt.c · awp.c: navigation.moveTo(자리, 속도) · avd.c: moveTo(만든 길, 걷기 속도) · avr.c: b = 0
        T16::Swim { speed, t, .. } | T16::Stroll { speed, t, .. } | T16::SwimPanic { speed, t } => {
            if let Some(p) = *t {
                m.move_to(c, p.x, p.y, p.z, *speed);
            }
        }
        T16::SwimAvoid { far, path, .. } => {
            let p = path.take();
            if water_spec(m, c).is_some() {
                super::swimnav::move_path(m, p, *far);
            }
        }
        T16::Flock { recalc, .. } => *recalc = 0,
        T16::Puff => {
            if let Some(s) = st_mut(m) {
                s.puff_in = 1;
                s.puff_out = 0;
            }
        }
        T16::Breath => breath_target(m, c),
        T16::GoToWater { t } => {
            if let Some(p) = *t {
                m.move_to(c, p.x, p.y, p.z, 1.0);
            }
        }
        T16::SwimUp { done } => {
            *done = false;
            if let Some(s) = st_mut(m) {
                s.swim_up = true;
            }
        }
        T16::PhantomStrategy { timer } => {
            *timer = 10;
            if let Some(s) = st_mut(m) {
                s.swoop = false;
            }
            phantom_anchor(m, c);
        }
        T16::PhantomSweep => {}
        T16::PhantomCircle => {
            let r = (5.0 + m.rng.next_float() * 10.0, -4.0 + m.rng.next_float() * 9.0, if m.rng.next_bool() { 1.0 } else { -1.0 });
            if let Some(s) = st_mut(m) {
                s.circle.1 = r.0;
                s.circle.2 = r.1;
                s.circle.3 = r.2;
            }
            phantom_circle_point(m);
        }
        T16::PhantomTarget { .. } => {}
        T16::BeeWander => {
            // baa.l.g: 벌집이 있고 22 밖이면 벌집 쪽, 아니면 보는 쪽으로 — azj.a(8, 7, 방향, π/2, 2, 1) 근사: 8 칸 안 90° 안 빈 칸 (10 번)
            let dir = super::bee::wander_dir(m, c);
            let (bx, by, bz) = bpos(m.b.pos);
            for _ in 0..10 {
                let (dx, dy, dz) = (m.rng.next_int_n(17) - 8, m.rng.next_int_n(15) - 7, m.rng.next_int_n(17) - 8);
                if (dx as f64) * dir.x + (dz as f64) * dir.z < 0.0 {
                    continue;
                }
                let (x, y, z) = (bx + dx, by + dy, bz + dz);
                // 땅 위 2 칸 안 (azj.a 의 aboveSolid 2 · 1 근사)
                let ground = (1..=2).any(|k| c.block(x, y - k, z) >> 4 != 0);
                if c.block(x, y, z) >> 4 == 0 && ground {
                    set_swim(m, Some(DVec3::new(x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.5)), 1.0);
                    break;
                }
            }
        }
        T16::TraderDespawn => {}
        T16::Bee(b) => super::bee::start(b, m, c, _fx),
        T16::Panda(x) => super::panda::start(x, m, c, _fx),
        T16::Fox(x) => super::fox::start(x, m, c, _fx),
        T16::CatGift(x) => super::catgift::start(x, m, c, _fx),
        T16::DolphinT(x) => super::dolphin::start(x, m, c, _fx),
        T16::Raid(r) => super::raid::start(r, m, c, _fx),
        T16::LayEgg(t) => super::turtle::start(t, m, c),
        T16::TurtleHome(t) => super::turtle::go_home_start(t, m, c),
        T16::TrampleEgg(t) => super::turtle::trample_start(t, m, c),
        T16::Beach(t) => super::beach::start(t, m, c),
    }
}

pub fn reset(t: &mut T16, m: &mut Mob, c: &Ctx, _fx: &mut Vec<Fx>) {
    match t {
        // ---- ai165 ---- awt.d: navigation.stop() · awp.d·avd.d: 상태만 (길은 그대로 — 정품) · avr.d: stopFollowing
        T16::Swim { .. } | T16::Stroll { .. } => m.nav.clear(),
        T16::SwimPanic { .. } => {}
        T16::SwimAvoid { from, .. } => *from = None,
        T16::BeeWander => set_swim(m, None, 0.0),
        T16::Flock { .. } => school::stop_following(m.eid),
        T16::Puff => {
            if let Some(s) = st_mut(m) {
                s.puff_in = 0;
            }
        }
        T16::Breath => {}
        T16::GoToWater { .. } => set_swim(m, None, 0.0),
        T16::SwimUp { .. } => {
            if let Some(s) = st_mut(m) {
                s.swim_up = false;
            }
            set_swim(m, None, 0.0);
        }
        T16::PhantomStrategy { .. } => {
            // bds.c.d: 돌 중심을 땅 위 10 + rand(20) 로 (MOTION_BLOCKING 높이)
            let (ax, _, az) = st(m).map(|s| s.anchor).unwrap_or_default();
            let top = top(c, ax, az);
            let up = 10 + m.rng.next_int_n(20);
            if let Some(s) = st_mut(m) {
                s.anchor = (ax, top + up, az);
            }
        }
        T16::PhantomSweep => {
            m.attack_target = None;
            if let Some(s) = st_mut(m) {
                s.swoop = false;
            }
        }
        T16::Bee(b) => super::bee::reset(b, m, c),
        T16::Panda(x) => super::panda::reset(x, m, c),
        T16::Fox(x) => super::fox::reset(x, m, c),
        T16::CatGift(x) => super::catgift::reset(x, m, c),
        T16::DolphinT(x) => super::dolphin::reset(x, m, c),
        T16::Raid(r) => super::raid::reset(r, m, c, _fx),
        T16::LayEgg(t) => super::turtle::reset(t, m),
        T16::TurtleHome(t) => super::turtle::go_home_reset(t, m),
        T16::TrampleEgg(t) => super::turtle::trample_reset(t),
        T16::Beach(t) => super::beach::reset(t),
        _ => {}
    }
}

pub fn update(t: &mut T16, m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) {
    match t {
        T16::Flock { recalc, .. } => {
            // avr.e: 10 틱마다 azy.eT pathToLeader — navigation.moveTo(대장, 1.0)
            *recalc -= 1;
            if *recalc <= 0 {
                *recalc = 10;
                if school::is_follower(m.eid, c) {
                    if let Some(l) = school::leader(m.eid).and_then(|l| c.ent(l)).cloned() {
                        m.move_to_ent(c, &l, 1.0);
                    }
                }
            }
        }
        T16::SwimAvoid { from, far, near, .. } => {
            // avd.e: 7 칸 안이면 뛰기 속도, 아니면 걷기 속도 (navigation.setSpeedModifier)
            if let Some(e) = from.and_then(|f| c.ent(f)) {
                m.nav.speed = if dist_sq(e.pos, m.b.pos) < 49.0 { *near } else { *far };
            }
        }
        T16::Breath => {
            // avh.e: 숨 쉴 자리 다시 찾아 moveTo + moveRelative(0.02, (xxa, yya, zza)) + move(속도) 를 한 번 더
            breath_target(m, c);
            let (x, y, z) = (m.move_strafe, st(m).map(|s| s.yya).unwrap_or(0.0), m.move_forward);
            move_relative(m, 0.02, x, y, z);
            let v = m.b.vel;
            m.b.move_entity(c.w, v.x, v.y, v.z);
        }
        T16::SwimUp { done } => {
            // ---- ai165 ---- bde.e.e: 바다 높이 −1 아래이고 (길 끝났거나 bde.eO 다음 칸 가까움) 이면 azj.b(4, 8, (x, 바다−1, z)) 쪽 자리로
            // moveTo(속도 1.0) — 못 찾으면 d(멈춤) = 참
            let sea = sea(c) as f64;
            if m.b.pos.y < sea - 1.0 && (m.nav.no_path() || drowned_close_to_next(m)) {
                let to = DVec3::new(m.b.pos.x, sea - 1.0, m.b.pos.z);
                let dir = DVec3::new(to.x - m.b.pos.x, to.y - m.b.pos.y, to.z - m.b.pos.z);
                match super::swimnav::random_pos(m, c, 4, 8, Some(dir), std::f64::consts::FRAC_PI_2) {
                    None => *done = true,
                    Some(p) => {
                        m.move_to(c, p.x, p.y, p.z, 1.0);
                    }
                }
            }
        }
        T16::PhantomStrategy { timer } => {
            // bds.c.e: 돌기 중이면 b--, 0 이면 덮치기 + 다음 (8 + rand(4)) × 20, 소리
            if st(m).is_some_and(|s| !s.swoop) {
                *timer -= 1;
                if *timer <= 0 {
                    if let Some(s) = st_mut(m) {
                        s.swoop = true;
                    }
                    phantom_anchor(m, c);
                    *timer = (8 + m.rng.next_int_n(4)) * 20;
                    let p = 0.95 + m.rng.next_float() * 0.1;
                    fx.push(Fx::Sound { name: "entity.phantom.swoop", x: m.b.pos.x, y: m.b.pos.y, z: m.b.pos.z, vol: 10.0, pitch: p });
                }
            }
        }
        T16::PhantomSweep => {
            // bds.i.e: 대상 발 + 반 키로, 상자 0.2 늘려 닿으면 때림 → 돌기, 막혔거나 맞았으면 돌기
            let Some(tg) = m.attack_target.and_then(|t| c.ent(t)) else { return };
            let to = DVec3::new(tg.pos.x, tg.pos.y + (tg.bb.max.y - tg.bb.min.y) * 0.5, tg.pos.z);
            let hit = m.b.bb.grow(0.2, 0.2, 0.2).intersects(&tg.bb);
            let tid = tg.eid;
            if let Some(s) = st_mut(m) {
                s.move_to = to;
            }
            if hit {
                let dmg = m.attrs.attack as f32;
                fx.push(Fx::Attack { by: m.eid, target: tid, damage: dmg, knock: 0, fire: 0 });
                if let Some(s) = st_mut(m) {
                    s.swoop = false;
                }
                let (x, y, z) = bpos(m.b.pos);
                fx.push(Fx::Effect { id: 1039, x, y, z });
            } else if m.b.collided_h || m.hurt_time > 0 {
                if let Some(s) = st_mut(m) {
                    s.swoop = false;
                }
            }
        }
        T16::PhantomCircle => {
            // bds.e.e: 가끔 높이·반지름·방향·각 바꿈, 다다르면 다음 점, 위/아래가 막히면 높이 고침
            if m.rng.next_int_n(350) == 0 {
                let h = -4.0 + m.rng.next_float() * 9.0;
                if let Some(s) = st_mut(m) {
                    s.circle.2 = h;
                }
            }
            if m.rng.next_int_n(250) == 0 {
                if let Some(s) = st_mut(m) {
                    s.circle.1 += 1.0;
                    if s.circle.1 > 15.0 {
                        s.circle.1 = 5.0;
                        s.circle.3 = -s.circle.3;
                    }
                }
            }
            if m.rng.next_int_n(450) == 0 {
                let a = m.rng.next_float() * 2.0 * std::f32::consts::PI;
                if let Some(s) = st_mut(m) {
                    s.circle.0 = a;
                }
                phantom_circle_point(m);
            }
            let near = st(m).is_some_and(|s| dist_sq(s.move_to, m.b.pos) < 4.0);
            if near {
                phantom_circle_point(m);
            }
            let (bx, by, bz) = bpos(m.b.pos);
            let mt = st(m).map(|s| s.move_to.y).unwrap_or(m.b.pos.y);
            if mt < m.b.pos.y && c.block(bx, by - 1, bz) >> 4 != 0 {
                if let Some(s) = st_mut(m) {
                    s.circle.2 = s.circle.2.max(1.0);
                }
                phantom_circle_point(m);
            }
            if mt > m.b.pos.y && c.block(bx, by + 1, bz) >> 4 != 0 {
                if let Some(s) = st_mut(m) {
                    s.circle.2 = s.circle.2.min(-1.0);
                }
                phantom_circle_point(m);
            }
        }
        T16::TraderDespawn => {
            // bfp.eW: DespawnDelay > 0 이면 줄이고 0 이 되면 사라짐 (끈·이름 없을 때)
            if let Some(s) = st_mut(m) {
                if s.despawn_delay > 0 {
                    s.despawn_delay -= 1;
                    if s.despawn_delay == 0 && m.custom_name.is_empty() && !m.leashed {
                        m.removed = true;
                    }
                }
            }
        }
        T16::Bee(b) => super::bee::update(b, m, c, fx),
        T16::Panda(x) => super::panda::update(x, m, c, fx),
        T16::Fox(x) => super::fox::update(x, m, c, fx),
        T16::CatGift(x) => super::catgift::update(x, m, c, fx),
        T16::DolphinT(x) => super::dolphin::update(x, m, c, fx),
        T16::Raid(r) => super::raid::update(r, m, c, fx),
        T16::LayEgg(t) => super::turtle::update(t, m, c, fx),
        T16::TurtleHome(t) => super::turtle::go_home_update(t, m, c),
        T16::TrampleEgg(t) => super::turtle::trample_update(t, m, c, fx),
        T16::Beach(t) => super::beach::update(t, m, c),
        _ => {}
    }
}

/// ---- ai165 ---- avh.g findAirPosition: (x−1..x+1, y..y+8, z−1..z+1) 를 x 먼저·y·z 차례로 (fx.b betweenClosed) 보아
/// 숨 쉴 칸 (fluid 비었거나 거품 기둥 · isPathfindable(LAND) = 충돌 모양이 꽉 찬 블록 아님 — 유리도 막힘) — 없으면 (x, y+8, z). 그 위 칸으로 moveTo(1.0)
fn breath_target(m: &mut Mob, c: &Ctx) {
    let (x0, y0, z0) = ((m.b.pos.x - 1.0).floor() as i32, m.b.pos.y.floor() as i32, (m.b.pos.z - 1.0).floor() as i32);
    let (x1, y1, z1) = ((m.b.pos.x + 1.0).floor() as i32, (m.b.pos.y + 8.0).floor() as i32, (m.b.pos.z + 1.0).floor() as i32);
    let mut found = None;
    'o: for z in z0..=z1 {
        for y in y0..=y1 {
            for x in x0..=x1 {
                let raw = c.block(x, y, z);
                let bubble = crate::flat::ext(raw).is_some_and(|(b, _)| b.local() == "bubble_column");
                let empty = !super::swimnav::water_raw(raw) && !matches!(raw >> 4, 10 | 11);
                if (empty || bubble) && !super::swimnav::full_block(c, x, y, z) {
                    found = Some((x, y, z));
                    break 'o;
                }
            }
        }
    }
    let (x, y, z) = found.unwrap_or((m.b.pos.x.floor() as i32, (m.b.pos.y + 8.0).floor() as i32, m.b.pos.z.floor() as i32));
    m.move_to(c, x as f64, (y + 1) as f64, z as f64, 1.0);
}

/// ---- ai165 ---- 1.16 aqa.a(float, dcn) moveRelative: (xxa, yya, zza) 길이 > 1 이면 단위로 × 속도, yaw 로 돌려 속도에 더함 (y 그대로)
pub fn move_relative(m: &mut Mob, speed: f32, x: f32, y: f32, z: f32) {
    let (x, y, z) = (x as f64, y as f64, z as f64);
    let l2 = x * x + y * y + z * z;
    if l2 < 1.0e-7 {
        return;
    }
    let k = if l2 > 1.0 { 1.0 / l2.sqrt() } else { 1.0 } * speed as f64;
    let (x, y, z) = (x * k, y * k, z * k);
    let r = m.yaw * std::f32::consts::PI / 180.0;
    let (sn, cs) = (super::phys::mc_sin(r) as f64, super::phys::mc_cos(r) as f64);
    m.b.vel.x += x * cs - z * sn;
    m.b.vel.y += y;
    m.b.vel.z += z * cs + x * sn;
}

/// bds.c.g: 대상 위 20 + rand(20), 바다 높이 아래면 바다 높이 + 1
fn phantom_anchor(m: &mut Mob, c: &Ctx) {
    let Some(t) = m.attack_target.and_then(|t| c.ent(t)) else { return };
    let (x, y, z) = bpos(t.pos);
    let mut y = y + 20 + m.rng.next_int_n(20);
    if y < sea(c) {
        y = sea(c) + 1;
    }
    if let Some(s) = st_mut(m) {
        s.anchor = (x, y, z);
    }
}

/// bds.e.h: 돌 중심에서 (반지름·cos 각, −4 + 높이, 반지름·sin 각), 각 += 방향 × 15°
fn phantom_circle_point(m: &mut Mob) {
    let here = bpos(m.b.pos);
    let Some(s) = st_mut(m) else { return };
    if s.anchor == (0, 0, 0) {
        s.anchor = here;
    }
    s.circle.0 += s.circle.3 * 15.0 * std::f32::consts::PI / 180.0;
    let a = s.circle.0;
    s.move_to = DVec3::new(s.anchor.0 as f64 + (s.circle.1 * super::phys::mc_cos(a)) as f64, s.anchor.1 as f64 + (-4.0 + s.circle.2) as f64, s.anchor.2 as f64 + (s.circle.1 * super::phys::mc_sin(a)) as f64);
}

/// bap.a: 2 칸 늘린 상자 안 살아있는 것 (bo: 플레이어는 관전·창작 아닌 것, 물 동물(aqq.e) 아닌 것)
fn puff_near(m: &Mob, c: &Ctx) -> bool {
    let bb = m.b.bb.grow(2.0, 2.0, 2.0);
    c.ents.iter().any(|e| e.eid != m.eid && e.alive && bb.intersects(&e.bb) && puff_victim(e))
}

fn puff_victim(e: &Ent) -> bool {
    if e.player {
        return !e.invulnerable;
    }
    !matches!(e.kind, Some(Kind::Squid | Kind::Guardian)) && !matches!(e.kind, Some(Kind::M16(n)) if matches!(n.body(), Body16::Fish | Body16::Dolphin))
}

// ───────── 이동 ─────────

/// ai::update_move 갈래 (MoveControl). 다뤘으면 true
pub fn update_move(m: &mut Mob, c: &Ctx) -> bool {
    let Some(n) = n16(m) else { return false };
    match n.body() {
        Body16::Fish | Body16::Dolphin => {
            swim_control(m, c, n == N16::Dolphin);
            true
        }
        Body16::Flying if n == N16::Phantom => {
            phantom_control(m);
            true
        }
        Body16::Flying => {
            fly_control(m);
            true
        }
        Body16::Ground if n == N16::Drowned && water_body(m, c) => {
            drowned_control(m, c);
            true
        }
        Body16::Ground if n == N16::Drowned => {
            // ---- ai165 ---- bde.d 땅 갈래: 땅에 안 닿았으면 −0.008 뒤 보통 이동 제어(avb)
            if !m.b.on_ground {
                m.b.vel.y -= 0.008;
            }
            false
        }
        _ => false,
    }
}

/// avb.a(float, float, float) rotlerp
fn rotlerp(a: f32, b: f32, max: f32) -> f32 {
    super::ai::limit_angle(a, b, max)
}

/// azw.a FishMoveControl · baf.a DolphinMoveControl — ---- ai165 ---- 목표 = MoveControl 바라는 자리(ayl.c 가 길 따라 정함).
/// 정품은 MOVE_TO 를 끄지 않고 「길찾기가 안 끝났을 때」만 움직인다 (예전 isrv 의 1 칸 안이면 멈춤·돌고래 곧은 추격은 정품에 없음)
fn swim_control(m: &mut Mob, c: &Ctx, dolphin: bool) {
    if if dolphin { m.b.in_water } else { super::living::eyes_in_water(m, c) } {
        m.b.vel.y += 0.005;
    }
    let go = m.mv.active && !m.nav.no_path();
    if !go {
        m.ai_speed = 0.0;
        m.move_forward = 0.0;
        if dolphin {
            m.move_strafe = 0.0;
            if let Some(s) = st_mut(m) {
                s.yya = 0.0;
            }
        }
        return;
    }
    let (t, speed) = (DVec3::new(m.mv.x, m.mv.y, m.mv.z), m.mv.speed);
    let (dx, dy, dz) = (t.x - m.b.pos.x, t.y - m.b.pos.y, t.z - m.b.pos.z);
    let d2 = dx * dx + dy * dy + dz * dz;
    if dolphin {
        // baf.a: yaw 10 도 · 물이면 setSpeed(f × 0.02), pitch 5 도(±85), zza = cos × f, yya = −sin × f · 땅이면 setSpeed(f × 0.1)
        if d2 < 2.5000003E-7 {
            m.move_forward = 0.0;
            return;
        }
        let yaw = (dz.atan2(dx) * 180.0 / std::f64::consts::PI) as f32 - 90.0;
        m.yaw = rotlerp(m.yaw, yaw, 10.0);
        m.body_yaw = m.yaw;
        m.head_yaw = m.yaw;
        let sp = (speed * m.attrs.speed) as f32;
        if m.b.in_water {
            m.ai_speed = sp * 0.02;
            let h = (dx * dx + dz * dz).sqrt();
            let pitch = -((dy.atan2(h) * 180.0 / std::f64::consts::PI) as f32);
            m.pitch = rotlerp(m.pitch, super::phys::wrap180(pitch).clamp(-85.0, 85.0), 5.0);
            let cp = super::phys::mc_cos(m.pitch * std::f32::consts::PI / 180.0);
            let spp = super::phys::mc_sin(m.pitch * std::f32::consts::PI / 180.0);
            m.move_forward = cp * sp;
            if let Some(s) = st_mut(m) {
                s.yya = -spp * sp;
            }
        } else {
            // aqm.q setSpeed → zza 도 그 값
            m.ai_speed = sp * 0.1;
            m.move_forward = m.ai_speed;
        }
        return;
    }
    // azw.a: 속도 = lerp(0.125, 지금, e × 이동 속도), 수직 += 속도 × (dy/거리) × 0.1, yaw 90 도
    let sp = (speed * m.attrs.speed) as f32;
    m.ai_speed = m.ai_speed + 0.125 * (sp - m.ai_speed);
    m.move_forward = m.ai_speed;
    if dy != 0.0 {
        let d = d2.sqrt();
        m.b.vel.y += m.ai_speed as f64 * (dy / d) * 0.1;
    }
    if dx != 0.0 || dz != 0.0 {
        let yaw = (dz.atan2(dx) * 180.0 / std::f64::consts::PI) as f32 - 90.0;
        m.yaw = rotlerp(m.yaw, yaw, 90.0);
        m.body_yaw = m.yaw;
    }
}

/// bde.d DrownedMoveControl (물 갈래 — eW 이고 물속) — ---- ai165 ---- 목표 = MoveControl 바라는 자리, 길 끝났으면 멈춤 (정품)
fn drowned_control(m: &mut Mob, c: &Ctx) {
    let up = st(m).is_some_and(|s| s.swim_up);
    if m.attack_target.and_then(|t| c.ent(t)).is_some_and(|t| t.pos.y > m.b.pos.y) || up {
        m.b.vel.y += 0.002;
    }
    if !m.mv.active || m.nav.no_path() {
        m.ai_speed = 0.0;
        m.move_forward = 0.0;
        return;
    }
    let (dx, mut dy, dz) = (m.mv.x - m.b.pos.x, m.mv.y - m.b.pos.y, m.mv.z - m.b.pos.z);
    let d = (dx * dx + dy * dy + dz * dz).sqrt();
    dy /= d;
    let yaw = (dz.atan2(dx) * 180.0 / std::f64::consts::PI) as f32 - 90.0;
    m.yaw = rotlerp(m.yaw, yaw, 90.0);
    m.body_yaw = m.yaw;
    let sp = (m.mv.speed * m.attrs.speed) as f32;
    let s2 = m.ai_speed + 0.125 * (sp - m.ai_speed);
    m.ai_speed = s2;
    m.move_forward = s2;
    m.b.vel.x += s2 as f64 * dx * 0.005;
    m.b.vel.y += s2 as f64 * dy * 0.1;
    m.b.vel.z += s2 as f64 * dz * 0.005;
}

/// bds.g PhantomMoveControl: 움직일 곳(c) 으로 yaw 4 도씩, 속도 j 0.2..1.8, 속도를 직접 섞음
fn phantom_control(m: &mut Mob) {
    let Some(s) = st(m) else { return };
    let mt = s.move_to;
    let mut j = s.fly_speed;
    if m.b.collided_h {
        m.yaw += 180.0;
        j = 0.1;
    }
    let mut fx = (mt.x - m.b.pos.x) as f32;
    let fy = (mt.y - m.b.pos.y) as f32;
    let mut fz = (mt.z - m.b.pos.z) as f32;
    let h = ((fx * fx + fz * fz) as f64).sqrt();
    let k = 1.0 - ((fy * 0.7).abs() as f64) / h.max(1e-9);
    fx = (fx as f64 * k) as f32;
    fz = (fz as f64 * k) as f32;
    let h = ((fx * fx + fz * fz) as f64).sqrt();
    let all = ((fx * fx + fz * fz + fy * fy) as f64).sqrt().max(1e-9);
    let old = m.yaw;
    let want = (fz as f64).atan2(fx as f64) as f32;
    let a = super::phys::wrap180(m.yaw + 90.0);
    let b = super::phys::wrap180(want * 180.0 / std::f32::consts::PI);
    m.yaw = approach_degrees(a, b, 4.0) - 90.0;
    m.body_yaw = m.yaw;
    if super::phys::wrap180(old - m.yaw).abs() < 3.0 {
        j = approach(j, 1.8, 0.005 * (1.8 / j));
    } else {
        j = approach(j, 0.2, 0.025);
    }
    let pitch = -(((-fy) as f64).atan2(h) * 180.0 / std::f64::consts::PI) as f32;
    m.pitch = pitch;
    let yr = (m.yaw + 90.0) * std::f32::consts::PI / 180.0;
    let pr = pitch * std::f32::consts::PI / 180.0;
    let vx = j as f64 * super::phys::mc_cos(yr) as f64 * (fx as f64 / all).abs();
    let vz = j as f64 * super::phys::mc_sin(yr) as f64 * (fz as f64 / all).abs();
    let vy = j as f64 * super::phys::mc_sin(pr) as f64 * (fy as f64 / all).abs();
    let v = m.b.vel;
    m.b.vel = DVec3::new(v.x + (vx - v.x) * 0.2, v.y + (vy - v.y) * 0.2, v.z + (vz - v.z) * 0.2);
    if let Some(s) = st_mut(m) {
        s.fly_speed = j;
    }
    m.move_forward = 0.0;
}

/// afm.d(float, float, float) approachDegrees
fn approach_degrees(cur: f32, target: f32, max: f32) -> f32 {
    let d = super::phys::wrap180(target - cur);
    approach(cur, cur + d, max)
}

/// afm.c(float, float, float) approach
fn approach(cur: f32, target: f32, max: f32) -> f32 {
    let max = max.abs();
    if cur > target {
        (cur - max).max(target)
    } else {
        (cur + max).min(target)
    }
}

/// 벌 avc FlyingMoveControl(20, 늘 떠 있음): 목표로 속도 = 날기 속도 × e, 수직 따로
fn fly_control(m: &mut Mob) {
    let target = st(m).and_then(|s| s.swim);
    let Some((t, speed)) = target else {
        m.move_forward = 0.0;
        return;
    };
    let (dx, dy, dz) = (t.x - m.b.pos.x, t.y - m.b.pos.y, t.z - m.b.pos.z);
    let d2 = dx * dx + dy * dy + dz * dz;
    // ---- raid1165 ---- 벌 맴돌기(MoveControl.setWantedPosition): auy FlyingMoveControl 처럼 2.5E-7 까지 · 길 따라가기는 칸 닿음(1.0)
    let hover = st(m).is_some_and(|s| s.bee_hover);
    if d2 < if hover { 2.5e-7 } else { 1.0 } {
        set_swim(m, None, 0.0);
        m.move_forward = 0.0;
        return;
    }
    let yaw = (dz.atan2(dx) * 180.0 / std::f64::consts::PI) as f32 - 90.0;
    m.yaw = rotlerp(m.yaw, yaw, 90.0);
    m.body_yaw = m.yaw;
    // 날기 속도 0.6 (baa.eZ arl.e)
    let f = (speed * 0.6) as f32;
    m.ai_speed = f;
    m.move_forward = f;
    let h = (dx * dx + dz * dz).sqrt();
    let pitch = -((dy.atan2(h) * 180.0 / std::f64::consts::PI) as f32);
    m.pitch = rotlerp(m.pitch, pitch, 20.0);
    m.b.vel.y += if dy > 0.0 { f as f64 * 0.1 } else { -(f as f64) * 0.1 } * (dy.abs() / d2.sqrt());
}

/// living::on_living_update 의 travel 갈래 (aqm.g 덮어쓰기). 다뤘으면 true
pub fn custom_move(m: &mut Mob, c: &Ctx) -> bool {
    let Some(n) = n16(m) else { return false };
    let (yaw, f) = (m.yaw, m.move_forward);
    match n.body() {
        Body16::Fish | Body16::Dolphin if m.b.in_water => {
            // azw.g / baf.g: moveRelative(0.01 또는 속도, 입력) · move · ×0.9 · 대상 없으면 −0.005
            // ---- ai165 ---- 돌고래는 (xxa, yya, zza) 셋을 함께 (aqa.a moveRelative — yya = baf.a 의 −sin×속도)
            if n == N16::Dolphin {
                let (x, y) = (m.move_strafe, st(m).map(|s| s.yya).unwrap_or(0.0));
                move_relative(m, m.ai_speed, x, y, f);
            } else {
                m.b.move_flying(yaw, 0.0, f, 0.01);
            }
            let v = m.b.vel;
            m.b.move_entity(c.w, v.x, v.y, v.z);
            m.b.vel.x *= 0.9;
            m.b.vel.y *= 0.9;
            m.b.vel.z *= 0.9;
            if m.attack_target.is_none() {
                m.b.vel.y -= 0.005;
            }
            true
        }
        Body16::Flying => {
            // aqh FlyingMob.g: 물 0.02 ×0.8 · 용암 0.02 ×0.5 · 공중 미끄럼 0.91 (땅이면 블록 미끄럼 × 0.91), 중력 없음
            if m.b.in_water {
                m.b.move_flying(yaw, 0.0, f, 0.02);
                let v = m.b.vel;
                m.b.move_entity(c.w, v.x, v.y, v.z);
                m.b.vel.x *= 0.8;
                m.b.vel.y *= 0.8;
                m.b.vel.z *= 0.8;
            } else if m.b.in_lava(c.w) {
                m.b.move_flying(yaw, 0.0, f, 0.02);
                let v = m.b.vel;
                m.b.move_entity(c.w, v.x, v.y, v.z);
                m.b.vel.x *= 0.5;
                m.b.vel.y *= 0.5;
                m.b.vel.z *= 0.5;
            } else {
                let fr = 0.91f32;
                let g = 0.16277137f32 / (fr * fr * fr);
                m.b.move_flying(yaw, 0.0, f, if m.b.on_ground { 0.1 * g } else { 0.02 });
                let v = m.b.vel;
                m.b.move_entity(c.w, v.x, v.y, v.z);
                m.b.vel.x *= fr as f64;
                m.b.vel.y *= fr as f64;
                m.b.vel.z *= fr as f64;
            }
            true
        }
        Body16::Ground if n == N16::Drowned && m.b.in_water && drowned_swims(m, c) => {
            // bde.g: moveRelative(0.01) · move · ×0.9
            m.b.move_flying(yaw, 0.0, f, 0.01);
            let v = m.b.vel;
            m.b.move_entity(c.w, v.x, v.y, v.z);
            m.b.vel.x *= 0.9;
            m.b.vel.y *= 0.9;
            m.b.vel.z *= 0.9;
            true
        }
        _ => false,
    }
}

// ───────── 틱 ─────────

/// 물 몹의 숨 (bay.a(int) handleAirSupply · baf 숨 4800 — 공기 밖 숨은 aqm 이 줄인다). 다뤘으면 true
pub fn water_air(m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) -> bool {
    // bej.cM canBreatheUnderwater = true (1.13+ 좀비 갈래 — 좀비·허스크·좀비 주민·좀비 피글린·드라운드): 숨이 안 줄어 물속에서 드라운드로 바뀔 수 있다
    if crate::flat::on() && matches!(m.kind, Kind::Zombie | Kind::PigZombie | Kind::M16(N16::Drowned)) {
        if m.air != 300 {
            m.air = 300;
            m.meta_dirty = true;
        }
        return true;
    }
    let Some(n) = n16(m) else { return false };
    let before = m.air;
    match n.body() {
        Body16::Fish => {
            // bay.a: 살아 있고 물 밖이면 숨 −1, −20 이면 0 으로 + 익사 2 · 물이면 300
            if m.alive() && !m.b.in_water {
                m.air -= 1;
                if m.air == -20 {
                    m.air = 0;
                    super::living::self_damage(m, Source::Drown, 2.0, c, fx);
                }
            } else {
                m.air = 300;
            }
        }
        Body16::Dolphin => {
            // aqm 숨: 눈이 물속이면 −1 (0 아래 −20 마다 익사 2), 아니면 baf.m = 바로 4800 · baf.a(int) 비움
            let eyes = is_water(c, m.b.pos.x.floor() as i32, (m.b.pos.y + m.eye_height() as f64).floor() as i32, m.b.pos.z.floor() as i32);
            if m.alive() && eyes {
                m.air -= 1;
                if m.air == -20 {
                    m.air = 0;
                    super::living::self_damage(m, Source::Drown, 2.0, c, fx);
                }
            } else if m.air < 4800 {
                // ---- ai165 ---- baf.m(int) increaseAirSupply 덮어씀: 물 밖이면 한 번에 4800 (aqm 기본 +4 가 아님)
                m.air = 4800;
            }
        }
        _ => return false,
    }
    if before != m.air && (m.air % 20 == 0 || m.air == 300 || m.air == 4800) {
        m.meta_dirty = true;
    }
    true
}

thread_local! {
    /// 좀비가 물에 잠긴 틱 · 드라운드로 바뀌기까지 남은 틱 (bej.bq InWaterTime · bs DrownedConversionTime) — eid 로
    static DROWN: std::cell::RefCell<std::collections::HashMap<i32, (i32, i32)>> = std::cell::RefCell::new(std::collections::HashMap::new());
}

/// m() 앞부분 (aqm.j tick → 몹별 j() · k() aiStep 앞)
pub fn pre_living(m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) {
    if !crate::flat::on() {
        return;
    }
    if m.kind == Kind::Zombie {
        zombie_drown(m, c, fx);
        return;
    }
    let Some(n) = n16(m) else { return };
    // bds.k · 드라운드(bej.k): 햇빛에 탐 (bej.eN 이 드라운드도 참 — bde.eN 은 거짓이지만 bej.k 의 Q()=isSunBurnTick 으로 늘 탐)
    if matches!(n, N16::Phantom | N16::Drowned) && !m.child() && c.is_day16() && !m.b.in_water {
        let f = m.light_brightness(c);
        let (x, y, z) = (m.b.pos.x.floor() as i32, (m.b.pos.y + m.eye_height() as f64).floor() as i32, m.b.pos.z.floor() as i32);
        if f > 0.5 && m.rng.next_float() * 30.0 < (f - 0.4) * 2.0 && c.can_see_sky(x, y, z) {
            if m.equipment[4].is_none() {
                super::living::set_fire(m, 8);
            }
        }
    }
    // ---- ai165 ---- azy.j 무리 크기 되돌리기 · bde.aJ 드라운드 길찾기 바꿔 끼우기 (물속이고 eW 면 물 길찾기 — 바뀌면 길을 비움)
    if matches!(n, N16::Cod | N16::Salmon | N16::TropicalFish) {
        school::tick(m, c);
    }
    if n == N16::Drowned {
        let w = m.b.in_water && drowned_swims(m, c);
        if st(m).is_some_and(|s| s.water_nav != w) {
            if let Some(s) = st_mut(m) {
                s.water_nav = w;
            }
            m.nav.clear();
            m.meta_dirty = true;
        }
    }
    match n {
        N16::Pufferfish => {
            // bap.j: 닿으면 부풂 (0→1, 40 틱 뒤 1→2), 멀어지면 60/100 틱 뒤 줄어듦
            let (mut puff, mut pin, mut pout) = st(m).map(|s| (s.puff, s.puff_in, s.puff_out)).unwrap_or_default();
            let before = puff;
            if m.alive() && m.b.in_water {
                if pin > 0 {
                    if puff == 0 {
                        fx.push(snd(m, "entity.puffer_fish.blow_up"));
                        puff = 1;
                    } else if pin > 40 && puff == 1 {
                        fx.push(snd(m, "entity.puffer_fish.blow_up"));
                        puff = 2;
                    }
                    pin += 1;
                } else if puff != 0 {
                    if pout > 60 && puff == 2 {
                        fx.push(snd(m, "entity.puffer_fish.blow_out"));
                        puff = 1;
                    } else if pout > 100 && puff == 1 {
                        fx.push(snd(m, "entity.puffer_fish.blow_out"));
                        puff = 0;
                    }
                    pout += 1;
                }
            }
            if let Some(s) = st_mut(m) {
                s.puff = puff;
                s.puff_in = pin;
                s.puff_out = pout;
            }
            if before != puff {
                m.refresh_size();
                m.meta_dirty = true;
            }
            // bap.k: 부풀었으면 0.3 늘린 상자 안 몹을 쏨 · a_(플레이어) 닿은 플레이어
            if puff > 0 {
                let bb = m.b.bb.grow(0.3, 0.3, 0.3);
                let victims: Vec<i32> = c.ents.iter().filter(|e| e.eid != m.eid && e.alive && puff_victim(e) && (if e.player { m.b.bb.intersects(&e.bb) } else { bb.intersects(&e.bb) })).map(|e| e.eid).collect();
                for v in victims {
                    fx.push(Fx::Attack { by: m.eid, target: v, damage: (1 + puff) as f32, knock: 0, fire: 0 });
                    fx.push(Fx::M12(super::m12::M12Fx::Effect { target: v, id: 19, dur: 60 * puff, amp: 0 }));
                    fx.push(snd(m, "entity.puffer_fish.sting"));
                }
            }
        }
        N16::Dolphin => {
            // baf.j: 물·비면 습기 2400, 아니면 −1 (0 아래면 말라 1 피해), 땅이면 퍼덕
            let wet = m.b.in_water || c.raining && c.can_see_sky(m.b.pos.x.floor() as i32, m.b.pos.y.floor() as i32, m.b.pos.z.floor() as i32);
            let mut mo = st(m).map(|s| s.moisture).unwrap_or(2400);
            if wet {
                mo = 2400;
            } else {
                mo -= 1;
                if mo <= 0 {
                    super::living::self_damage(m, Source::Drown, 1.0, c, fx);
                }
                if m.b.on_ground {
                    m.b.vel.x += ((m.rng.next_float() * 2.0 - 1.0) * 0.2) as f64;
                    m.b.vel.y += 0.5;
                    m.b.vel.z += ((m.rng.next_float() * 2.0 - 1.0) * 0.2) as f64;
                    m.yaw = m.rng.next_float() * 360.0;
                    m.b.on_ground = false;
                    m.b.air_borne = true;
                }
            }
            let old = st(m).map(|s| s.moisture).unwrap_or(2400);
            if (old > 0) != (mo > 0) || mo % 200 == 0 && old != mo {
                m.meta_dirty = true;
            }
            if let Some(s) = st_mut(m) {
                s.moisture = mo;
            }
        }
        N16::Cod | N16::Salmon | N16::TropicalFish => {}
        N16::Bee => super::bee::server_step(m, c, fx),
        N16::Panda => {
            super::panda::server_step(m, c, fx);
            super::panda::eat_step(m, fx);
        }
        N16::Fox => {
            super::fox::server_step(m, c, fx);
            super::fox::eat_step(m, fx);
        }
        N16::Cat => super::catgift::server_step(m, c, fx),
        N16::Piglin | N16::PiglinBrute | N16::Hoglin => {
            if n == N16::Piglin && st(m).is_some_and(|s| s.admire > 0) {
                piglin_admire(m, c, fx);
            }
            // ber.k / bem.k: 겉세계(네더가 아닌 곳)에서 면역이 아니고 AI 가 있으면 300 틱 뒤 좀비화 (피글린 → 좀비 피글린, 호글린 → 조글린)
            if c.w.dim != -1 && !st(m).is_some_and(|s| s.immune) && !m.no_ai {
                let t = st(m).map(|s| s.overworld_time).unwrap_or(0) + 1;
                if let Some(s) = st_mut(m) {
                    s.overworld_time = t;
                }
                if t > 300 {
                    zombify(m, fx);
                }
            } else if let Some(s) = st_mut(m) {
                s.overworld_time = 0;
            }
        }
        _ => {}
    }
    // azw.k: 물 밖 땅이면 퍼덕 (0.4 위, 옆 ±0.05) + 퍼덕 소리
    if n.body() == Body16::Fish && !m.b.in_water && m.b.on_ground && m.b.collided_v {
        m.b.vel.x += ((m.rng.next_float() * 2.0 - 1.0) * 0.05) as f64;
        m.b.vel.y += 0.4;
        m.b.vel.z += ((m.rng.next_float() * 2.0 - 1.0) * 0.05) as f64;
        m.b.on_ground = false;
        m.b.air_borne = true;
        let s = match n {
            N16::Cod => "entity.cod.flop",
            N16::Salmon => "entity.salmon.flop",
            N16::Pufferfish => "entity.puffer_fish.flop",
            _ => "entity.tropical_fish.flop",
        };
        fx.push(snd(m, s));
    }
}

fn snd(m: &mut Mob, name: &'static str) -> Fx {
    let p = (m.rng.next_float() - m.rng.next_float()) * 0.2 + 1.0;
    Fx::Sound { name, x: m.b.pos.x, y: m.b.pos.y, z: m.b.pos.z, vol: 1.0, pitch: p }
}

/// bej.j: 좀비가 눈까지 물에 잠긴 채 600 틱 → 바뀌기 시작(300 틱, 메타 17), 끝나면 드라운드 (bej.eY → b(aqe.q))
fn zombie_drown(m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) {
    let Extra::Zombie { kind: super::ZombieKind::Plain, .. } = m.x else { return };
    if !m.alive() || m.no_ai {
        return;
    }
    let eyes = is_water(c, m.b.pos.x.floor() as i32, (m.b.pos.y + m.eye_height() as f64).floor() as i32, m.b.pos.z.floor() as i32);
    let eid = m.eid;
    let done = DROWN.with(|d| {
        let mut d = d.borrow_mut();
        let e = d.entry(eid).or_insert((0, -1));
        if e.1 >= 0 {
            e.1 -= 1;
            if e.1 < 0 {
                d.remove(&eid);
                return true;
            }
        } else if eyes {
            e.0 += 1;
            if e.0 >= 600 {
                // bej.a(int): 바뀌는 중 = 300
                e.1 = 300;
            }
        } else {
            e.0 = -1;
        }
        false
    });
    if done {
        let mut d = Mob::new(Kind::M16(N16::Drowned), m.b.pos.x, m.b.pos.y, m.b.pos.z, m.rng.next_long());
        d.place(m.b.pos.x, m.b.pos.y, m.b.pos.z, m.yaw, m.pitch);
        d.custom_name = m.custom_name.clone();
        d.persistent = m.persistent;
        d.no_ai = m.no_ai;
        d.equipment = m.equipment.clone();
        if let Extra::Zombie { child: true, .. } = m.x {
            if let Some(s) = st_mut(&mut d) {
                s.baby = true;
            }
            d.refresh_size();
        }
        fx.push(Fx::Sound { name: "entity.zombie.converted_to_drowned", x: m.b.pos.x, y: m.b.pos.y, z: m.b.pos.z, vol: 1.0, pitch: 1.0 });
        fx.push(Fx::Spawn(Box::new(d)));
        m.removed = true;
    }
}

/// 좀비가 드라운드로 바뀌는 중인가 (메타 — v1165 좀비 17)
pub fn zombie_converting(eid: i32) -> bool {
    DROWN.with(|d| d.borrow().get(&eid).is_some_and(|e| e.1 >= 0))
}

/// ber.eT · bem.eY: 좀비 피글린(1.8 좀비 피그맨) / 조글린으로, 구역질 효과 10 초, 소리
fn zombify(m: &mut Mob, fx: &mut Vec<Fx>) {
    let Some(n) = n16(m) else { return };
    let (kind, sound) = match n {
        N16::Hoglin => (Kind::M16(N16::Zoglin), "entity.hoglin.converted_to_zombified"),
        N16::PiglinBrute => (Kind::PigZombie, "entity.piglin_brute.converted_to_zombified"),
        _ => (Kind::PigZombie, "entity.piglin.converted_to_zombified"),
    };
    let mut z = Mob::new(kind, m.b.pos.x, m.b.pos.y, m.b.pos.z, m.rng.next_long());
    z.place(m.b.pos.x, m.b.pos.y, m.b.pos.z, m.yaw, m.pitch);
    z.custom_name = m.custom_name.clone();
    z.persistent = m.persistent;
    if kind == Kind::PigZombie {
        z.equipment = m.equipment.clone();
    }
    super::effects::add(&mut z, crate::potion::Effect { id: 9, amp: 0, dur: 200, ambient: false, particles: true });
    fx.push(Fx::Sound { name: sound, x: m.b.pos.x, y: m.b.pos.y, z: m.b.pos.z, vol: 1.0, pitch: 1.0 });
    fx.push(Fx::Spawn(Box::new(z)));
    m.removed = true;
}

/// living::living_sound 갈래 — 돌고래·드라운드 물 갈래, 복어 등
pub fn living_sound(m: &mut Mob) -> Option<Option<&'static str>> {
    let n = n16(m)?;
    // ---- sp1165b ---- bab.I: 길듦 → 사랑 중(eS) 이면 purr · 1/4 purreow · 아니면 ambient / 안 길듦 → stray_ambient
    if n == N16::Cat {
        if let Extra::Animal(a) = &m.x {
            if a.tamed {
                let love = a.in_love > 0;
                return Some(Some(if love {
                    "entity.cat.purr"
                } else if m.rng.next_int_n(4) == 0 {
                    "entity.cat.purreow"
                } else {
                    "entity.cat.ambient"
                }));
            }
        }
    }
    Some(match n {
        N16::Dolphin if m.b.in_water => Some("entity.dolphin.ambient_water"),
        N16::Drowned if m.b.in_water => Some("entity.drowned.ambient_water"),
        N16::Turtle if m.b.in_water => None,
        N16::Turtle if m.child() => Some("entity.turtle.ambient_land"),
        N16::Zoglin | N16::Hoglin if m.attack_target.is_some() => Some(if n == N16::Zoglin { "entity.zoglin.angry" } else { "entity.hoglin.angry" }),
        N16::Piglin if m.attack_target.is_some() => Some("entity.piglin.angry"),
        _ => n.ambient(),
    })
}

/// living::variant_sound 갈래 (아픔·죽음)
pub fn variant_sound(m: &Mob, death: bool) -> Option<&'static str> {
    let n = n16(m)?;
    Some(match (n, death) {
        (N16::Drowned, false) if m.b.in_water => "entity.drowned.hurt_water",
        (N16::Drowned, true) if m.b.in_water => "entity.drowned.death_water",
        (N16::Turtle, false) if m.child() => "entity.turtle.hurt_baby",
        (N16::Turtle, true) if m.child() => "entity.turtle.death_baby",
        (_, false) => n.hurt(),
        (_, true) => n.death(),
    })
}

/// 경험치 (getExperienceReward): 파괴수·피글린 야수 20 (bdv·bev f=20), 떠돌이 상인 0 (bfp — aqn 기본 f=0 은 상인 경험치 없음),
/// 물고기·돌고래 1 + rand(3) (bay.d — 정품은 세계 난수, 여기선 몹 난수: 미확인 차이). 나머지(괴물 5 · 동물 1 + rand(3))는 living 기본 갈래
pub fn xp(m: &mut Mob) -> Option<i32> {
    let n = n16(m)?;
    match n {
        N16::Ravager | N16::PiglinBrute => Some(20),
        N16::WanderingTrader => Some(0),
        _ if matches!(n.body(), Body16::Fish | Body16::Dolphin) => Some(1 + m.rng.next_int_n(3)),
        // 팬텀(bds f=5) · 비 Animal 1.16 몹은 living 의 _ => 5
        _ => None,
    }
}

/// 떨굼: 정품 jar 의 loot_tables/entities/<이름>.json (living::on_death 가 datapack::loot::entity_override 로 먼저 굴림).
/// 여기 오는 건 jar 가 없을 때 — 떨굼 없음 (다룬 것으로 true)
pub fn drop_few(m: &Mob) -> bool {
    matches!(m.kind, Kind::M16(_))
}

// ───────── 메타 · 저장 ─────────

/// 서버 안 1.8 꼴 메타 번호 = 1.16 번호 + 8
pub const META_OFF: u8 = 8;

/// bde.aJ: 드라운드는 물 길찾기(ayl)로 바꿀 때 setSwimming(true), 땅 길찾기로 돌아오면 false (공유 깃발 0x10)
pub fn swimming_flag(m: &Mob) -> bool {
    n16(m) == Some(N16::Drowned) && st(m).is_some_and(|s| s.water_nav)
}

pub fn write_meta(o: &mut Out, m: &Mob) {
    let Some(n) = n16(m) else { return };
    let Some(s) = st(m) else { return };
    let b = |o: &mut Out, i16: u8, v: i8| {
        o.u8(i16 + META_OFF).i8(v);
    };
    let int = |o: &mut Out, i16: u8, v: i32| {
        o.u8((2 << 5) | (i16 + META_OFF)).i32(v);
    };
    let pos = |o: &mut Out, i16: u8, p: (i32, i32, i32)| {
        o.u8((6 << 5) | (i16 + META_OFF)).i32(p.0).i32(p.1).i32(p.2);
    };
    let child = m.child() as i8;
    match n {
        N16::Cod | N16::Salmon | N16::TropicalFish | N16::Pufferfish => {
            b(o, 15, s.from_bucket as i8);
            if n == N16::Pufferfish {
                int(o, 16, s.puff);
            }
            if n == N16::TropicalFish {
                int(o, 16, s.variant);
            }
        }
        N16::Dolphin => {
            pos(o, 15, s.treasure);
            b(o, 16, s.got_fish as i8);
            int(o, 17, s.moisture);
        }
        N16::Turtle => {
            b(o, 15, child);
            pos(o, 16, s.home);
            b(o, 17, s.has_egg as i8);
            b(o, 18, s.laying_egg as i8);
            pos(o, 19, s.home);
            b(o, 20, s.going_home as i8);
            b(o, 21, 0);
        }
        N16::Drowned => {
            b(o, 15, child);
            int(o, 16, 0);
            b(o, 17, 0);
        }
        N16::Phantom => int(o, 15, s.size),
        N16::Panda => {
            b(o, 15, child);
            // ---- sp1165b ---- bal bp·bq·br (UNHAPPY·SNEEZE·EAT 셈)
            int(o, 16, s.panda_unhappy);
            int(o, 17, s.panda_sneeze);
            int(o, 18, s.panda_eat);
            b(o, 19, s.variant as i8);
            b(o, 20, s.variant2 as i8);
            b(o, 21, s.flags as i8);
        }
        N16::Fox => {
            b(o, 15, child);
            int(o, 16, s.variant);
            b(o, 17, s.flags as i8);
            // bah 18·19 TRUSTED_ID OptionalUUID (비었음 — v1165 new16 이 바꿈)
            int(o, 18, 0);
            int(o, 19, 0);
        }
        N16::Cat => {
            b(o, 15, child);
            // ---- sp1165b ---- are TamableAnimal: 16 깃발 (1 앉음 · 4 길듦) · 17 주인 OptionalUUID (글로 넘기고 v1165 meta 가 UUID 로)
            let (tamed, sitting, owner) = match &m.x {
                Extra::Animal(a) => (a.tamed, a.sitting, a.owner),
                _ => (false, false, None),
            };
            b(o, 16, (sitting as i8) | if tamed { 4 } else { 0 });
            o.u8((4 << 5) | (17 + META_OFF)).string(&owner.map(super::more::uuid_str).unwrap_or_default());
            int(o, 18, s.variant);
            // bab bt IS_LYING · bu RELAX_STATE_ONE (catgift 깃발) · bv 목걸이
            b(o, 19, (s.flags & super::catgift::LYING != 0) as i8);
            b(o, 20, (s.flags & super::catgift::RELAX_ONE != 0) as i8);
            int(o, 21, s.collar.unwrap_or(14));
        }
        N16::Bee => {
            b(o, 15, child);
            b(o, 16, s.flags as i8);
            int(o, 17, s.anger);
        }
        N16::Pillager => {
            b(o, 15, s.celebrating as i8);
            b(o, 16, s.charging as i8);
        }
        N16::Ravager => b(o, 15, s.celebrating as i8),
        N16::Piglin => {
            b(o, 15, s.immune as i8);
            b(o, 16, s.baby as i8);
            b(o, 17, s.charging as i8);
            b(o, 18, 0);
        }
        N16::PiglinBrute => b(o, 15, s.immune as i8),
        N16::Hoglin => {
            b(o, 15, child);
            b(o, 16, s.immune as i8);
        }
        N16::Zoglin => b(o, 15, s.baby as i8),
        N16::Strider => {
            b(o, 15, child);
            int(o, 16, 0);
            b(o, 17, s.cold as i8);
            b(o, 18, matches!(&m.x, Extra::Animal(a) if a.saddle) as i8);
        }
        N16::WanderingTrader => {
            b(o, 15, 0);
            int(o, 16, s.head_shake);
        }
        N16::TraderLlama => {
            b(o, 15, child);
            b(o, 16, 0);
            // bbb AbstractHorse 17 주인 OptionalUUID (빔)
            int(o, 17, 0);
            b(o, 18, 0);
            int(o, 19, s.variant2.max(1));
            int(o, 20, -1);
            int(o, 21, s.variant);
        }
    }
    // 1.16 Mob 깃발 공격 중(비트 4) — 서버 안 번호 30 (v1165 meta 가 합침)
    // ---- rest165 ---- 드라운드는 뺌: axm ZombieAttackGoal 이 정하는 m.aggressive 를 mob::track 이 30 으로 씀
    // (여기서 「대상 있음」으로 덮으면 실측에서 팔이 94% 들려 있었다 — 정품 38%)
    if m.attack_target.is_some() && matches!(n, N16::Piglin | N16::PiglinBrute | N16::Pillager | N16::Zoglin | N16::Hoglin | N16::Ravager) {
        o.u8(30).i8(1);
    }
}

/// 정품 저장 칸 (b(md) addAdditionalSaveData)
pub fn write_nbt(m: &Mob, t: &mut Compound) {
    let (Some(n), Some(s)) = (n16(m), st(m)) else { return };
    match n {
        N16::Cod | N16::Salmon | N16::TropicalFish | N16::Pufferfish => {
            t.set("FromBucket", Tag::Byte(s.from_bucket as i8));
            if n == N16::Pufferfish {
                t.set("PuffState", Tag::Int(s.puff));
            }
            if n == N16::TropicalFish {
                t.set("Variant", Tag::Int(s.variant));
            }
        }
        N16::Dolphin => {
            t.set("TreasurePosX", Tag::Int(s.treasure.0));
            t.set("TreasurePosY", Tag::Int(s.treasure.1));
            t.set("TreasurePosZ", Tag::Int(s.treasure.2));
            t.set("GotFish", Tag::Byte(s.got_fish as i8));
            t.set("Moistness", Tag::Int(s.moisture));
        }
        N16::Turtle => {
            t.set("HomePosX", Tag::Int(s.home.0));
            t.set("HomePosY", Tag::Int(s.home.1));
            t.set("HomePosZ", Tag::Int(s.home.2));
            t.set("HasEgg", Tag::Byte(s.has_egg as i8));
        }
        N16::Phantom => {
            t.set("AX", Tag::Int(s.anchor.0));
            t.set("AY", Tag::Int(s.anchor.1));
            t.set("AZ", Tag::Int(s.anchor.2));
            t.set("Size", Tag::Int(s.size));
        }
        N16::Panda => {
            t.set("MainGene", Tag::Str(panda_gene(s.variant).into()));
            t.set("HiddenGene", Tag::Str(panda_gene(s.variant2).into()));
        }
        N16::Fox => t.set("Type", Tag::Str(if s.variant == 1 { "snow" } else { "red" }.into())),
        N16::Cat => {
            t.set("CatType", Tag::Int(s.variant));
            t.set("CollarColor", Tag::Byte(s.collar.unwrap_or(14) as i8));
            // ---- sp1165b ---- are.b(md): Owner(UUID int×4, 있을 때) · Sitting(orderedToSit)
            if let Extra::Animal(a) = &m.x {
                if let Some(u) = a.owner.filter(|_| a.tamed) {
                    t.set("Owner", Tag::Ints(vec![(u >> 96) as i32, (u >> 64) as i32, (u >> 32) as i32, u as i32]));
                }
            }
            t.set("Sitting", Tag::Byte(s.sit_order as i8));
        }
        N16::Bee => {
            // baa.b(md): HivePos·FlowerPos (있을 때) · HasNectar · HasStung · TicksSincePollination · CannotEnterHiveTicks · CropsGrownSincePollination · aqs.c AngerTime·AngryAt
            if let Some(h) = s.hive {
                t.set("HivePos", super::hive::pos_tag(h));
            }
            if let Some(f) = s.flower {
                t.set("FlowerPos", super::hive::pos_tag(f));
            }
            t.set("HasNectar", Tag::Byte((s.flags & super::bee::F_NECTAR != 0) as i8));
            t.set("HasStung", Tag::Byte((s.flags & super::bee::F_STUNG != 0) as i8));
            t.set("TicksSincePollination", Tag::Int(s.bee_poll));
            t.set("CannotEnterHiveTicks", Tag::Int(s.bee_stay_out));
            t.set("CropsGrownSincePollination", Tag::Int(s.bee_crops));
            t.set("AngerTime", Tag::Int(s.anger));
            if let Some(u) = s.angry_at {
                t.set("AngryAt", uuid_tag(u));
            } else {
                t.remove("AngryAt");
            }
        }
        N16::Piglin | N16::PiglinBrute | N16::Hoglin => {
            t.set(if n == N16::Hoglin { "IsImmuneToZombification" } else { "IsImmuneToZombification" }, Tag::Byte(s.immune as i8));
            t.set("TimeInOverworld", Tag::Int(s.overworld_time));
            if n == N16::Piglin && s.baby {
                t.set("IsBaby", Tag::Byte(1));
            }
        }
        N16::Zoglin => {
            if s.baby {
                t.set("IsBaby", Tag::Byte(1));
            }
        }
        N16::WanderingTrader => t.set("DespawnDelay", Tag::Int(s.despawn_delay)),
        N16::TraderLlama => {
            t.set("Variant", Tag::Int(s.variant));
            t.set("Strength", Tag::Int(s.variant2));
        }
        N16::Drowned if m.child() => t.set("IsBaby", Tag::Byte(1)),
        _ => {}
    }
}

pub fn read_nbt(t: &Compound, m: &mut Mob) {
    let Some(n) = n16(m) else { return };
    let has = |k: &str| t.get(k).is_some();
    let int = |k: &str| t.int(k) as i32;
    let byte = |k: &str| t.boolean(k);
    let mut resize = false;
    if let Some(s) = st_mut(m) {
        match n {
            N16::Cod | N16::Salmon | N16::TropicalFish | N16::Pufferfish => {
                s.from_bucket = byte("FromBucket");
                if n == N16::Pufferfish {
                    s.puff = int("PuffState").clamp(0, 2);
                    resize = true;
                }
                if n == N16::TropicalFish {
                    s.variant = int("Variant");
                }
            }
            N16::Dolphin => {
                s.treasure = (int("TreasurePosX"), int("TreasurePosY"), int("TreasurePosZ"));
                s.got_fish = byte("GotFish");
                if has("Moistness") {
                    s.moisture = int("Moistness");
                }
            }
            N16::Turtle => {
                s.home = (int("HomePosX"), int("HomePosY"), int("HomePosZ"));
                s.has_egg = byte("HasEgg");
            }
            N16::Phantom => {
                if has("AX") {
                    s.anchor = (int("AX"), int("AY"), int("AZ"));
                }
                s.size = int("Size").clamp(0, 64);
                resize = true;
            }
            N16::Panda => {
                s.variant = panda_gene_of(&t.str("MainGene"));
                s.variant2 = panda_gene_of(&t.str("HiddenGene"));
            }
            N16::Fox => s.variant = (t.str("Type") == "snow") as i32,
            N16::Cat => {
                s.variant = int("CatType");
                if has("CollarColor") {
                    s.collar = Some(t.int("CollarColor") as i32);
                }
                // ---- sp1165b ---- are.a(md) Sitting (주인은 아래 owner_of_nbt — Animal 칸)
                s.sit_order = byte("Sitting");
            }
            N16::Bee => {
                s.hive = t.compound("HivePos").map(super::hive::pos_of);
                s.flower = t.compound("FlowerPos").map(super::hive::pos_of);
                let mut f = s.flags & !(super::bee::F_NECTAR | super::bee::F_STUNG);
                if byte("HasNectar") {
                    f |= super::bee::F_NECTAR;
                }
                if byte("HasStung") {
                    f |= super::bee::F_STUNG;
                }
                s.flags = f;
                s.bee_poll = int("TicksSincePollination");
                s.bee_stay_out = int("CannotEnterHiveTicks");
                s.bee_crops = int("CropsGrownSincePollination");
                s.anger = int("AngerTime");
                s.angry_at = t.ints("AngryAt").filter(|v| v.len() == 4).map(|v| v.iter().fold(0u128, |a, &x| (a << 32) | x as u32 as u128));
            }
            N16::Piglin | N16::PiglinBrute | N16::Hoglin => {
                s.immune = byte("IsImmuneToZombification");
                s.overworld_time = int("TimeInOverworld");
                s.baby = n == N16::Piglin && byte("IsBaby");
                resize = s.baby;
            }
            N16::Zoglin | N16::Drowned => {
                s.baby = byte("IsBaby");
                resize = s.baby;
            }
            N16::WanderingTrader => s.despawn_delay = int("DespawnDelay"),
            N16::TraderLlama => {
                s.variant = int("Variant");
                s.variant2 = int("Strength");
            }
            _ => {}
        }
    }
    // azw.eL requiresCustomPersistence: 양동이에서 나온 물고기는 안 사라짐
    if st(m).is_some_and(|s| s.from_bucket) {
        m.persistent = true;
    }
    if n == N16::Phantom {
        let sz = st(m).map(|s| s.size).unwrap_or(0);
        m.attrs.attack = (6 + sz) as f64;
    }
    // ---- sp1165b ---- are.a(md): Owner (int×4 UUID) 있으면 주인·길듦, Sitting → 앉음 깃발 (v(bq))
    if n == N16::Cat {
        super::catgift::loaded(t, m);
    }
    if resize {
        m.refresh_size();
    }
}

/// bal.a 유전자 이름 (0 normal 1 lazy 2 worried 3 playful 4 brown 5 weak 6 aggressive)
const PANDA_GENES: [&str; 7] = ["normal", "lazy", "worried", "playful", "brown", "weak", "aggressive"];

/// mp.a(UUID) putUUID: int 4 개 (높은 것부터)
pub fn uuid_tag(u: u128) -> Tag {
    Tag::Ints(vec![(u >> 96) as u32 as i32, (u >> 64) as u32 as i32, (u >> 32) as u32 as i32, u as u32 as i32])
}

fn panda_gene(i: i32) -> &'static str {
    PANDA_GENES.get(i as usize).copied().unwrap_or("normal")
}

fn panda_gene_of(s: &str) -> i32 {
    PANDA_GENES.iter().position(|g| *g == s).unwrap_or(0) as i32
}

// ───────── 처음 나올 때 · 스폰 ─────────

/// onInitialSpawn (finalizeSpawn) 몹별. 다룬 종류면 true
pub fn initial_spawn(m: &mut Mob) -> bool {
    let Some(n) = n16(m) else { return false };
    // aqn.a: 따라가는 거리 덤 (가우스 × 0.05 곱하기)
    let g = m.rng.next_gaussian() * 0.05;
    m.attrs.follow *= 1.0 + g;
    match n {
        N16::TropicalFish => {
            // baw.a: 90% 정해진 22 가지 중, 아니면 무작위 (모양 2 · 무늬 6 · 색 15·15)
            let v = if m.rng.next_float() < 0.9 {
                TROPICAL_COMMON[m.rng.next_int_n(TROPICAL_COMMON.len() as i32) as usize]
            } else {
                let shape = m.rng.next_int_n(2);
                let pat = m.rng.next_int_n(6);
                let base = m.rng.next_int_n(15);
                let col = m.rng.next_int_n(15);
                shape | pat << 8 | base << 16 | col << 24
            };
            if let Some(s) = st_mut(m) {
                s.variant = v;
            }
        }
        N16::Dolphin => {
            // baf.a: 숨 = 4800, 고개 0
            m.air = 4800;
            m.pitch = 0.0;
        }
        N16::Turtle => {
            let p = bpos(m.b.pos);
            if let Some(s) = st_mut(m) {
                s.home = p;
            }
        }
        N16::Phantom => {
            // bds.a: 돌 중심 = 지금 + 위 5, 크기 0
            let p = bpos(m.b.pos);
            if let Some(s) = st_mut(m) {
                s.anchor = (p.0, p.1 + 5, p.2);
                s.size = 0;
            }
            m.attrs.attack = 6.0;
        }
        N16::Drowned => {
            // bde.a(aos): 10% 삼지창(10/16) · 낚싯대(6/16), 3% 앵무조개 껍데기 왼손 (isrv 장비 칸 0 만 — 왼손은 다음)
            if m.rng.next_float() > 0.9 {
                let k = m.rng.next_int_n(16);
                let name = if k < 10 { "trident" } else { "fishing_rod" };
                let id = if name == "fishing_rod" { Some(346) } else { crate::flat::item_named(name).map(|x| x.id as i16) };
                if let Some(id) = id {
                    m.equipment[0] = Some(Item::new(id, 1, 0));
                }
            }
            // bej: 아기 5%
            if m.rng.next_float() < 0.05 {
                if let Some(s) = st_mut(m) {
                    s.baby = true;
                }
                m.refresh_size();
            }
        }
        N16::Panda => {
            // bal.a: 유전자 둘 (bal.a.a(Random) — 무게 normal 1 lazy 1 worried 1 playful 1 brown 1(열성) weak 1(열성) aggressive 1 근사 미확인), 10% 아기 아님
            let a = m.rng.next_int_n(7);
            let b = m.rng.next_int_n(7);
            if let Some(s) = st_mut(m) {
                s.variant = a;
                s.variant2 = b;
            }
        }
        N16::Fox => {
            // bah.a: 눈 바이옴이면 눈여우 (isrv 는 바이옴 번호 12·13·26·30·31·140·158 — 생성 쪽에서 initial_spawn_biome 로)
            // ---- sp1165b ---- bah.a(aos) populateDefaultEquipmentSlots: 0.2 로 입에 아이템
            super::fox::spawn_item(m);
        }
        N16::Cat => {
            // bab.a: CatType = rand(11) (마녀 오두막이면 검정 10 — 다음)
            let v = m.rng.next_int_n(11);
            if let Some(s) = st_mut(m) {
                s.variant = v;
            }
        }
        N16::Pillager => {
            // bdt.a(aos): 쇠뇌 (isrv 는 쇠뇌 아이템 — 있으면, 없으면 활)
            let id = crate::flat::item_named("crossbow").map(|x| x.id as i16).unwrap_or(261);
            m.equipment[0] = Some(Item::new(id, 1, 0));
        }
        N16::Piglin => {
            // bes.a: 아기 아니면 20% 쇠뇌 · 아니면 금 검, 갑옷 칸마다 10% 금 (근사 — bes.a(aqf,…) 칸 순서 미확인)
            if m.rng.next_float() < 0.2 {
                if let Some(s) = st_mut(m) {
                    s.baby = true;
                }
                m.refresh_size();
            } else {
                let held = if m.rng.next_float() < 0.5 { crate::flat::item_named("crossbow").map(|x| x.id as i16).unwrap_or(283) } else { 283 };
                m.equipment[0] = Some(Item::new(held, 1, 0));
                for (slot, id) in [(4usize, 314i16), (3, 315), (2, 316), (1, 317)] {
                    if m.rng.next_float() < 0.1 {
                        m.equipment[slot] = Some(Item::new(id, 1, 0));
                    }
                }
            }
        }
        N16::PiglinBrute => m.equipment[0] = Some(Item::new(286, 1, 0)),
        N16::Hoglin => {
            if m.rng.next_float() < 0.2 {
                m.set_age(-24000);
            }
        }
        N16::WanderingTrader => {
            if let Some(s) = st_mut(m) {
                s.despawn_delay = 48000;
            }
        }
        N16::TraderLlama => {
            // bbe.a: 변종 rand(4), 세기 (rand(5) 에 무게 — bbe.fu 근사: 1 + rand(5))
            let v = m.rng.next_int_n(4);
            let s2 = 1 + m.rng.next_int_n(5);
            if let Some(s) = st_mut(m) {
                s.variant = v;
                s.variant2 = s2;
            }
        }
        _ => {}
    }
    m.health = m.attrs.max_health as f32;
    true
}

/// baw.b 정해진 열대어 22 (모양 | 무늬 << 8 | 몸 색 << 16 | 무늬 색 << 24)
const TROPICAL_COMMON: [i32; 22] = [
    tf(1, 0, 1, 7),
    tf(0, 5, 7, 7),
    tf(0, 5, 7, 11),
    tf(1, 5, 0, 7),
    tf(0, 1, 11, 7),
    tf(0, 0, 1, 0),
    tf(1, 0, 6, 3),
    tf(1, 3, 10, 4),
    tf(1, 5, 0, 14),
    tf(1, 0, 0, 4),
    tf(1, 2, 0, 7),
    tf(1, 5, 0, 1),
    tf(0, 3, 9, 6),
    tf(0, 4, 5, 3),
    tf(1, 4, 14, 0),
    tf(0, 2, 7, 14),
    tf(1, 3, 14, 0),
    tf(0, 5, 0, 4),
    tf(1, 0, 14, 0),
    tf(0, 1, 7, 0),
    tf(0, 3, 9, 4),
    tf(0, 5, 4, 4),
];

/// baw.a(모양 무늬, 몸 색, 무늬 색) — baw.a 열거: a KOB(0,0) b SUNSTREAK(0,1) c SNOOPER(0,2) d DASHER(0,3) e BRINELY(0,4) f SPOTTY(0,5)
/// g FLOPPER(1,0) h STRIPEY(1,1) i GLITTER(1,2) j BLOCKFISH(1,3) k BETTY(1,4) l CLAYFISH(1,5). 위 표는 (모양, 무늬) 로 풀어 적음
const fn tf(shape: i32, pat: i32, base: i32, col: i32) -> i32 {
    shape | pat << 8 | base << 16 | col << 24
}

/// 1.16 스폰 자리 규칙 (ard SpawnPlacements). None = 1.8 규칙대로
pub fn can_spawn_here(m: &mut Mob, c: &Ctx) -> Option<bool> {
    let n = n16(m)?;
    let (x, y, z) = (m.b.pos.x.floor() as i32, m.b.bb.min.y.floor() as i32, m.b.pos.z.floor() as i32);
    Some(match n {
        // azw.b: 그 칸과 위 칸이 물
        N16::Cod | N16::Salmon | N16::Pufferfish | N16::TropicalFish => is_water(c, x, y, z) && is_water(c, x, y + 1, z),
        // baf.b: 45 < y < 바다 높이, 물 (바다 바이옴 — 목록이 거름)
        N16::Dolphin => y > 45 && y < sea(c) && is_water(c, x, y, z),
        // bde.a: 평화 아님 · 어둠 · (강이면 1/15, 아니면 1/40 + 바다 높이 −5 아래) · 물
        N16::Drowned => {
            let biome = c.w.chunks.get(&(x >> 4, z >> 4)).map(|ch| ch.biome(x & 15, z & 15)).unwrap_or(0);
            let river = matches!(biome, 7 | 11);
            let ok = c.difficulty != 0 && c.light(x, y, z) <= m.rng.next_int_n(8) && is_water(c, x, y, z);
            if river {
                m.rng.next_int_n(15) == 0 && ok
            } else {
                m.rng.next_int_n(40) == 0 && y < sea(c) - 5 && ok
            }
        }
        // bax.c: 모래 위, y < 바다 높이 + 4, 빛 > 8
        N16::Turtle => y < sea(c) + 4 && c.block(x, y - 1, z) >> 4 == 12 && c.light(x, y, z) > 8,
        // bah.c: 잔디·눈·고운 흙 위 + 빛 > 8 (azz.b)
        N16::Fox => matches!(c.block(x, y - 1, z) >> 4, 2 | 78 | 80 | 3) && c.light(x, y, z) > 8,
        N16::Panda | N16::Cat | N16::Bee | N16::TraderLlama => c.block(x, y - 1, z) >> 4 == 2 && c.light(x, y, z) > 8,
        // bes.b · bem.c: 아래가 사마귀 블록 아닌 것 (근사: 네더랙·영혼 흙 등 단단한 윗면)
        N16::Piglin | N16::Hoglin => c.block(x, y - 1, z) >> 4 != 0 && c.difficulty != 0,
        // bed.c: 용암 위 (위 칸 공기)
        N16::Strider => matches!(c.block(x, y, z) >> 4, 10 | 11) || matches!(c.block(x, y - 1, z) >> 4, 10 | 11),
        _ => return None,
    })
}

/// 물에 생기는 종류 (adt.a canSpawnAtLocation IN_WATER)
pub fn in_water_spawn(k: Kind) -> bool {
    matches!(k, Kind::M16(n) if matches!(n.body(), Body16::Fish | Body16::Dolphin) || n == N16::Drowned)
}

/// ps.bS 의 물 몹 갈래 (엔티티 충돌만)
pub fn ignore_liquid(k: Kind) -> bool {
    in_water_spawn(k)
}

// ───────── 1.16 바이옴 스폰 표 ─────────

/// 1.16.5 정품 생성 데이터 `reports/biomes/<이름>.json` 의 spawners (서버 jar `--reports`, 빌드 서버 ~/lane-v1165/gen 에서 뽑아 대조) 중
/// 새 몹 항목만, isrv 바이옴 번호(1.16 번호 = 1.8 번호 0..39 · 돌연변이 +128 · 1.13+ 새 바이옴 44.. 168.. 170..)로.
/// 1.8 에 있던 항목(무게·수 차이 — 예 1.16 바다 오징어 1~3)은 그대로 둔다 (docs/lanes/mob1165.md「미확인」)
pub fn add_spawns(biome: u8, t: super::spawn::Type, v: &mut Vec<super::spawn::Entry>) {
    use super::spawn::{e, Type};
    let k = |n: N16| Some(Kind::M16(n));
    match t {
        Type::Monster => match biome {
            // ocean · frozen_ocean · deep_ocean · lukewarm·cold · deep_warm·deep_lukewarm·deep_cold·deep_frozen (warm_ocean 44 은 없음)
            0 | 10 | 24 | 45..=50 => v.push(e(k(N16::Drowned), 5, 1, 1)),
            7 => v.push(e(k(N16::Drowned), 100, 1, 1)),
            11 => v.push(e(k(N16::Drowned), 1, 1, 1)),
            8 => v.push(e(k(N16::Piglin), 15, 4, 4)),
            // crimson_forest
            171 => {
                v.push(e(k(N16::Hoglin), 9, 3, 4));
                v.push(e(k(N16::Piglin), 5, 3, 4));
            }
            _ => {}
        },
        Type::Creature => match biome {
            16 => v.push(e(k(N16::Turtle), 5, 2, 5)),
            21 | 22 => v.push(e(k(N16::Panda), 1, 1, 2)),
            168 | 169 => v.push(e(k(N16::Panda), 80, 1, 2)),
            // taiga·taiga_hills·snowy_taiga(+hills)·giant_tree_taiga(+hills)·taiga_mountains·snowy_taiga_mountains·giant_spruce_taiga(+hills)
            5 | 19 | 30..=33 | 133 | 158 | 160 | 161 => v.push(e(k(N16::Fox), 8, 2, 4)),
            // nether_wastes · soul_sand_valley · crimson · warped · basalt_deltas
            8 | 170..=173 => v.push(e(k(N16::Strider), 60, 1, 2)),
            _ => {}
        },
        Type::Water => match biome {
            0 | 24 => v.push(e(k(N16::Dolphin), 1, 1, 2)),
            44 | 45 | 47 | 48 => v.push(e(k(N16::Dolphin), 2, 1, 2)),
            _ => {}
        },
        Type::WaterAmbient => match biome {
            0 | 24 => v.push(e(k(N16::Cod), 10, 3, 6)),
            46 | 49 => {
                v.push(e(k(N16::Cod), 15, 3, 6));
                v.push(e(k(N16::Salmon), 15, 1, 5));
            }
            10 | 50 => v.push(e(k(N16::Salmon), 15, 1, 5)),
            45 | 48 => {
                v.push(e(k(N16::Cod), if biome == 45 { 15 } else { 8 }, 3, 6));
                v.push(e(k(N16::Pufferfish), 5, 1, 3));
                v.push(e(k(N16::TropicalFish), 25, 8, 8));
            }
            44 => {
                v.push(e(k(N16::Pufferfish), 15, 1, 3));
                v.push(e(k(N16::TropicalFish), 25, 8, 8));
            }
            47 => v.push(e(k(N16::TropicalFish), 25, 8, 8)),
            7 | 11 => v.push(e(k(N16::Salmon), 5, 1, 5)),
            _ => {}
        },
        _ => {}
    }
}

// ───────── 플레이어 손 쓰기 ─────────

/// azw.b(bfw, aot): 물 양동이(326)로 물고기 → 물고기 양동이 (isflat 확장 아이템). 다뤘으면 true
pub fn interact(srv: &mut crate::server::Server, i: usize, target: i32) -> bool {
    let Some(mi) = srv.mobs.list.iter().position(|m| m.eid == target) else { return false };
    let Kind::M16(n) = srv.mobs.list[mi].kind else { return false };
    if n == N16::Piglin {
        return piglin_interact(srv, i, mi);
    }
    // ---- sp1165b ---- bab.b 고양이 길들이기·앉기·목걸이 · baf.b 돌고래 물고기 받기
    if n == N16::Cat && srv.mobs.list[mi].alive() {
        return super::catgift::interact(srv, i, mi);
    }
    if n == N16::Dolphin && srv.mobs.list[mi].alive() {
        return super::dolphin::interact(srv, i, mi);
    }
    if n.body() != Body16::Fish || !srv.mobs.list[mi].alive() {
        return false;
    }
    let Some(h) = srv.players[i].inv.held_item().cloned() else { return false };
    if h.id != 326 {
        return false;
    }
    let bucket = match n {
        N16::Cod => "cod_bucket",
        N16::Salmon => "salmon_bucket",
        N16::Pufferfish => "pufferfish_bucket",
        _ => "tropical_fish_bucket",
    };
    let Some(bid) = crate::flat::item_named(bucket).map(|x| x.id as i16) else { return false };
    let m = &mut srv.mobs.list[mi];
    let pos = m.b.pos;
    let variant = st(m).map(|s| s.variant).unwrap_or(0);
    m.removed = true;
    let mut it = Item::new(bid, 1, 0);
    if n == N16::TropicalFish {
        let mut tag = Compound::new();
        tag.set("BucketVariantTag", Tag::Int(variant));
        it.tag = Some(tag);
    }
    // aot.a(bfw, aot, aot) 물병 바꾸기 꼴: 하나면 바꿔 끼움, 아니면 하나 빼고 넣기
    let p = &mut srv.players[i];
    let held = p.inv.held;
    if h.count <= 1 {
        p.inv.main[held] = Some(it);
    } else {
        if let Some(x) = &mut p.inv.main[held] {
            x.count -= 1;
        }
        if let Some(left) = p.inv.add(it) {
            crate::entity::drop_from_player(srv, i, left, true);
        }
    }
    srv.send_inventory(i);
    super::sound(srv, "item.bucket.fill_fish", pos.x, pos.y, pos.z, 1.0, 1.0);
    true
}

thread_local! {
    /// chu PhantomSpawner.a 다음 시도까지 틱 (정품도 레벨마다 하나, 0 에서 시작)
    static PHANTOM_NEXT: std::cell::Cell<i32> = const { std::cell::Cell::new(0) };
}

/// ---- mob1165 ---- 1.16 chu PhantomSpawner.a(aag, 적 생성, 동물 생성) — 1.16.5 서버 겉세계에서만.
/// doInsomnia(기본 참 — 1.8 규칙 표에 없어 "false" 일 때만 끔) 이고 적 생성이면 틱마다 줄여 0 이 되면 +(60 + rand 60)×20. 하늘 어둡기 < 5 면 쉼.
/// 관전 아닌 플레이어마다: 바다 높이(63) 이상·하늘 보임 → 그 자리 실효 난이도 > rand×3 → time_since_rest(최소 1) 로
/// rand(값) ≥ 72000 이면 위 20+rand15 · 동 −10+rand21 · 남 −10+rand21 칸이 빈 칸(통과·액체 아님)일 때 1 + rand(난이도+1) 마리
pub fn phantom_spawner(srv: &mut crate::server::Server, hostile: bool) -> i32 {
    if !crate::flat::on() || srv.world.dim != 0 || !hostile || srv.level.rule("doInsomnia") == "false" {
        return 0;
    }
    let left = PHANTOM_NEXT.with(|c| {
        c.set(c.get() - 1);
        c.get()
    });
    if left > 0 {
        return 0;
    }
    let add = (60 + srv.mobs.rng().next_int_n(60)) * 20;
    PHANTOM_NEXT.with(|c| c.set(c.get() + add));
    if srv.dims.here.weather.sky_sub < 5 {
        return 0;
    }
    let mut total = 0;
    for i in 0..srv.players.len() {
        let p = &srv.players[i];
        if !p.joined || p.spectator() || p.dead {
            continue;
        }
        let (x, y, z) = (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
        if y < 63 || !crate::randtick::can_see_sky(srv, x, y, z) {
            continue;
        }
        let eff = super::spawn::local_additional(srv, p.x, p.z);
        let rest = crate::stats::get(&srv.players[i].stats, "stat.timeSinceRest").max(1);
        let r = srv.mobs.rng();
        if !(eff > r.next_float() * 3.0) {
            continue;
        }
        if r.next_int_n(rest) < 72000 {
            continue;
        }
        let (py, px, pz) = (y + 20 + r.next_int_n(15), x - 10 + r.next_int_n(21), z - 10 + r.next_int_n(21));
        let s = srv.world.get(px, py, pz);
        // bsg.a isValidEmptySpawnBlock 근사: 충돌 없는 칸·액체 아님 (레드스톤 신호원·막는 태그는 안 봄)
        let id = s >> 4;
        if !(id == 0 || !crate::block::row(id).solid) || matches!(id, 8..=11) {
            continue;
        }
        let n = 1 + srv.mobs.rng().next_int_n(srv.level.difficulty() as i32 + 1);
        for _ in 0..n {
            super::summon(srv, Kind::M16(N16::Phantom), px as f64 + 0.5, py as f64, pz as f64 + 0.5);
        }
        total += n;
    }
    total
}

/// ---- mob1165 ---- bet.a(bes, bfw, aot) PiglinAi.mobInteract: 어른·감상 중 아님·손에 금괴(물물교환 화폐 bet.b) 면
/// 하나 떼어 왼손에 들고 ayd.N ADMIRING_ITEM 120 틱 · 멈춤. 감상 막힘(맞은 뒤 ADMIRING_DISABLED)은 맞는 동안으로 근사
fn piglin_interact(srv: &mut crate::server::Server, i: usize, mi: usize) -> bool {
    let m = &srv.mobs.list[mi];
    if !m.alive() || m.child() || m.hurt_time > 0 || st(m).is_some_and(|s| s.admire > 0) {
        return false;
    }
    let Some(h) = srv.players[i].inv.held_item().cloned() else { return false };
    if h.id != 266 {
        return false;
    }
    let p = &mut srv.players[i];
    let held = p.inv.held;
    if h.count <= 1 {
        p.inv.main[held] = None;
    } else if let Some(x) = &mut p.inv.main[held] {
        x.count -= 1;
    }
    srv.send_inventory(i);
    let m = &mut srv.mobs.list[mi];
    m.nav.clear();
    if let Some(s) = st_mut(m) {
        s.admire = 120;
    }
    true
}

/// ---- audit1165 ---- 1.16 피글린 바닥 금괴(266) 줍기 → 120틱 감상 후 물물교환 (bet.a wantsToPickUp / pickUpItem)
pub fn piglin_pick_up(srv: &mut crate::server::Server, k: usize) {
    let m = &srv.mobs.list[k];
    if !m.alive() || m.removed || m.child() || m.hurt_time > 0 || st(m).is_some_and(|s| s.admire > 0) {
        return;
    }
    let bb = m.b.bb;
    let (x0, y0, z0, x1, y1, z1) = (bb.min.x - 1.0, bb.min.y, bb.min.z - 1.0, bb.max.x + 1.0, bb.max.y, bb.max.z + 1.0);
    let (me, mx, my, mz) = (m.eid, m.b.pos.x, m.b.pos.y, m.b.pos.z);
    let mut got = None;
    for e in srv.entities.iter_mut() {
        if e.removed {
            continue;
        }
        let crate::entity::Kind::Item { item, pickup_delay, .. } = &e.kind else { continue };
        if *pickup_delay > 0 || item.count <= 0 || item.id != 266 {
            continue;
        }
        if !(e.x + 0.125 > x0 && e.x - 0.125 < x1 && e.y + 0.25 > y0 && e.y < y1 && e.z + 0.125 > z0 && e.z - 0.125 < z1) {
            continue;
        }
        got = Some((e.eid, item.clone()));
        e.removed = true;
        break;
    }
    let Some((eid, item)) = got else { return };
    if item.count > 1 {
        let mut rest = item;
        rest.count -= 1;
        let r = &mut srv.mobs.list[k].rng;
        let (vx, vz) = (r.next_double() * 0.2 - 0.1, r.next_double() * 0.2 - 0.1);
        crate::entity::spawn_item_motion_delay(srv, mx, my, mz, rest, vx, 0.2, vz, 0);
    }
    let m = &mut srv.mobs.list[k];
    m.nav.clear();
    if let Some(s) = st_mut(m) {
        s.admire = 120;
    }
    let mut c = crate::proto::Out::id(0x0D);
    c.varint(eid).varint(me);
    super::broadcast_near(srv, mx, mz, &c);
}

/// ---- mob1165 ---- 감상 중: 멈춰 있고, 맞으면 그만(금괴는 사라짐 — bet.a(bes, false) 는 화폐면 아무것도 안 던짐),
/// 120 틱 다 차면 bet.a(bes, true) → bet.i 물물교환 표를 굴려 가까운 플레이어(없으면 앞)의 자리 + (0, 1, 0) 쪽으로 던짐
/// (arw.a: 눈 − 0.3 에서 방향 × 0.3, 줍기 지연 10) · 왼손 휘두름
fn piglin_admire(m: &mut Mob, c: &Ctx, fx: &mut Vec<Fx>) {
    let left = st(m).map(|s| s.admire).unwrap_or(0) - 1;
    if m.hurt_time > 0 {
        if let Some(s) = st_mut(m) {
            s.admire = 0;
        }
        return;
    }
    m.nav.clear();
    if let Some(s) = st_mut(m) {
        s.admire = left;
    }
    if left > 0 {
        return;
    }
    let items = crate::datapack::loot::gameplay("minecraft:gameplay/piglin_bartering", "minecraft:piglin", m.rng.next_long());
    if items.is_empty() {
        return;
    }
    let pos = m.b.pos;
    let near = c.ents.iter().filter(|e| e.player && e.alive && !e.invulnerable && dist_sq(e.pos, pos) < 256.0).min_by(|a, b| dist_sq(a.pos, pos).total_cmp(&dist_sq(b.pos, pos))).map(|e| e.pos);
    let to = near.unwrap_or_else(|| {
        let r = m.yaw.to_radians() as f64;
        DVec3::new(pos.x - r.sin() * 2.0, pos.y, pos.z + r.cos() * 2.0)
    });
    let eye = pos.y + m.eye_height() as f64 - 0.3f32 as f64;
    let (dx, dy, dz) = (to.x - pos.x, to.y + 1.0 - pos.y, to.z - pos.z);
    let l = (dx * dx + dy * dy + dz * dz).sqrt().max(1.0e-4);
    let v = (dx / l * 0.3f32 as f64, dy / l * 0.3f32 as f64, dz / l * 0.3f32 as f64);
    fx.push(Fx::Animation { eid: m.eid, anim: 0 });
    for item in items {
        fx.push(Fx::Throw { x: pos.x, y: eye, z: pos.z, item, v });
    }
}

/// ---- mob1165 ---- 1.16 aag.tick 엔티티 고리: spawn-animals 가 꺼졌으면 Animal(azz)·WaterAnimal(bay — 물고기·돌고래·오징어),
/// spawn-npcs 가 꺼졌으면 Npc(bfi — 주민·떠돌이 상인)를 ad() 로 지운다. 1.16.5 서버만 (1.8 은 mob::add 가 처음부터 거절)
pub fn props_remove(srv: &mut crate::server::Server) {
    if !crate::flat::on() || (srv.props.spawn_animals && srv.props.spawn_npcs) {
        return;
    }
    let (a, n) = (srv.props.spawn_animals, srv.props.spawn_npcs);
    for m in srv.mobs.list.iter_mut() {
        let water = matches!(m.kind, Kind::Squid) || matches!(m.kind, Kind::M16(x) if matches!(x.body(), Body16::Fish | Body16::Dolphin));
        let npc = matches!(m.kind, Kind::Villager | Kind::M16(N16::WanderingTrader));
        if !m.removed && ((!a && (m.kind.animal() || water)) || (!n && npc)) {
            m.removed = true;
        }
    }
}
