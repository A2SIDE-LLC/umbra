//! 몹 종류별 정품 숫자: pm EntityList 이름·번호, 크기(pk.a(float,float) setSize), 속성(aX applyEntityAttributes),
//! 소리(z/bo/bp), 경험치(b_ experienceValue), 몹 분류(pt EnumCreatureType).

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Creeper,
    Skeleton,
    Spider,
    Zombie,
    Slime,
    Enderman,
    Pig,
    Sheep,
    Cow,
    Chicken,
    Wolf,
    // rs-arrow 레인에서 더한 몹 (mob/more.rs)
    CaveSpider,
    Silverfish,
    Endermite,
    Mooshroom,
    Squid,
    Bat,
    IronGolem,
    SnowGolem,
    Villager,
    // rs-dim 레인 네더 몹 (mob/nether.rs)
    PigZombie,
    LavaSlime,
    Blaze,
    Ghast,
    // rs-dim 6번
    Witch,
    Ocelot,
    Rabbit,
    Horse,
    // rs-boss 레인 (mob/guardian.rs · mob/wither.rs)
    Guardian,
    Wither,
    // vs EntityGiantZombie (자연 스폰 없음 — /summon 만)
    Giant,
    // ---- isrv12b ---- 1.12.2 서버에만 있는 몹 (mob/m12.rs). ALL 이 아니라 ALL12 — 1.8.9 서버에선 이름으로도 못 찾는다
    Shulker,
    PolarBear,
    Llama,
    Vindicator,
    Evoker,
    Vex,
    Parrot,
    Illusioner,
    // ---- mods v5 5단계 ---- 모드 몹 (정의는 Extra::V5 — v5/ent.rs). ALL 에 넣지 않는다 (정품 이름으로 찾지 않음)
    V5,
    // ---- mob1165 ---- 1.16.5 서버에만 있는 1.13~1.16 몹 (mob/m16.rs). ALL16 — 1.16.5 서버에서만 찾는다
    M16(super::m16::N16),
}

pub const ALL: [Kind; 31] = [
    Kind::Creeper,
    Kind::Skeleton,
    Kind::Spider,
    Kind::Zombie,
    Kind::Slime,
    Kind::Enderman,
    Kind::Pig,
    Kind::Sheep,
    Kind::Cow,
    Kind::Chicken,
    Kind::Wolf,
    Kind::CaveSpider,
    Kind::Silverfish,
    Kind::Endermite,
    Kind::Mooshroom,
    Kind::Squid,
    Kind::Bat,
    Kind::IronGolem,
    Kind::SnowGolem,
    Kind::Villager,
    Kind::PigZombie,
    Kind::LavaSlime,
    Kind::Blaze,
    Kind::Ghast,
    Kind::Witch,
    Kind::Ocelot,
    Kind::Rabbit,
    Kind::Horse,
    Kind::Guardian,
    Kind::Wither,
    Kind::Giant,
];

/// ---- isrv12b ---- 1.12.2 서버에만 있는 몹 (vi 등록 69·102·103·36·34·35·105·37)
pub const ALL12: [Kind; 8] = [Kind::Shulker, Kind::PolarBear, Kind::Llama, Kind::Vindicator, Kind::Evoker, Kind::Vex, Kind::Parrot, Kind::Illusioner];

/// 이 서버에서 이름·번호로 찾을 수 있는 종류 (1.12.2 서버면 ALL + ALL12)
pub fn all_here() -> impl Iterator<Item = Kind> {
    let v12 = crate::ver::current().v19();
    let v16 = crate::flat::on();
    ALL.iter().copied().chain(ALL12.iter().copied().filter(move |_| v12)).chain(super::m16::ALL16.iter().copied().filter(move |_| v16))
}

/// 속성 기본값 (vy: a 최대 체력, b 따라가는 거리, c 넉백 저항, d 이동 속도, e 공격력)
#[derive(Clone, Copy, Debug)]
pub struct Attrs {
    pub max_health: f64,
    pub follow: f64,
    pub kb_resist: f64,
    pub speed: f64,
    pub attack: f64,
}

impl Kind {
    /// pm 번호 (S0F 종류)
    pub fn net_id(self) -> u8 {
        match self {
            Kind::Creeper => 50,
            Kind::Skeleton => 51,
            Kind::Spider => 52,
            Kind::Zombie => 54,
            Kind::Slime => 55,
            Kind::Enderman => 58,
            Kind::Pig => 90,
            Kind::Sheep => 91,
            Kind::Cow => 92,
            Kind::Chicken => 93,
            Kind::Wolf => 95,
            Kind::CaveSpider => 59,
            Kind::Silverfish => 60,
            Kind::Endermite => 67,
            Kind::Mooshroom => 96,
            Kind::Squid => 94,
            Kind::Bat => 65,
            Kind::IronGolem => 99,
            Kind::SnowGolem => 97,
            Kind::Villager => 120,
            Kind::PigZombie => 57,
            Kind::LavaSlime => 62,
            Kind::Blaze => 61,
            Kind::Ghast => 56,
            Kind::Witch => 66,
            Kind::Ocelot => 98,
            Kind::Rabbit => 101,
            Kind::Horse => 100,
            Kind::Guardian => 68,
            Kind::Wither => 64,
            Kind::Giant => 53,
            Kind::Shulker => 69,
            Kind::PolarBear => 102,
            Kind::Llama => 103,
            Kind::Vindicator => 36,
            Kind::Evoker => 34,
            Kind::Vex => 35,
            Kind::Parrot => 105,
            Kind::Illusioner => 37,
            // pm 30 ArmorStand (운반 엔티티 — 실제로는 S0E 78 로 보낸다, v5/ent.rs)
            Kind::V5 => 30,
            Kind::M16(n) => n.net_id(),
        }
    }
    /// 저장 id (청크 Entities 의 "id")
    pub fn name(self) -> &'static str {
        match self {
            Kind::Creeper => "Creeper",
            Kind::Skeleton => "Skeleton",
            Kind::Spider => "Spider",
            Kind::Zombie => "Zombie",
            Kind::Slime => "Slime",
            Kind::Enderman => "Enderman",
            Kind::Pig => "Pig",
            Kind::Sheep => "Sheep",
            Kind::Cow => "Cow",
            Kind::Chicken => "Chicken",
            Kind::Wolf => "Wolf",
            Kind::CaveSpider => "CaveSpider",
            Kind::Silverfish => "Silverfish",
            Kind::Endermite => "Endermite",
            Kind::Mooshroom => "MushroomCow",
            Kind::Squid => "Squid",
            Kind::Bat => "Bat",
            Kind::IronGolem => "VillagerGolem",
            Kind::SnowGolem => "SnowMan",
            Kind::Villager => "Villager",
            Kind::PigZombie => "PigZombie",
            Kind::LavaSlime => "LavaSlime",
            Kind::Blaze => "Blaze",
            Kind::Ghast => "Ghast",
            Kind::Witch => "Witch",
            Kind::Ocelot => "Ozelot",
            Kind::Rabbit => "Rabbit",
            Kind::Horse => "EntityHorse",
            Kind::Guardian => "Guardian",
            Kind::Wither => "WitherBoss",
            Kind::Giant => "Giant",
            // vi 옛 이름 (1.10 저장 꼴 — isrv 세계 저장은 옛 이름을 쓴다)
            Kind::Shulker => "Shulker",
            Kind::PolarBear => "PolarBear",
            Kind::Llama => "Llama",
            Kind::Vindicator => "VindicationIllager",
            Kind::Evoker => "EvocationIllager",
            Kind::Vex => "Vex",
            Kind::Parrot => "Parrot",
            Kind::Illusioner => "IllusionIllager",
            Kind::V5 => crate::v5::ent::SAVE_ID,
            Kind::M16(n) => n.save_id(),
        }
    }
    pub fn from_name(s: &str) -> Option<Kind> {
        all_here().find(|k| k.name().eq_ignore_ascii_case(s)).or_else(|| Self::from_name16(s))
    }
    /// ---- mob1165 ---- 1.16 이름은 minecraft: 없이도 (1.16.5 서버에서만)
    fn from_name16(s: &str) -> Option<Kind> {
        if !crate::flat::on() {
            return None;
        }
        super::m16::by_name(&s.to_ascii_lowercase()).map(Kind::M16)
    }
    /// 정품 /summon 이름 그대로 (대소문자 구분)
    pub fn from_save_id(s: &str) -> Option<Kind> {
        all_here().find(|k| k.name() == s).or_else(|| if s.contains(':') { None } else { Self::from_name16(s) })
    }
    /// ---- isrv12b ---- 1.12.2 서버에만 있는 몹
    pub fn only_1122(self) -> bool {
        ALL12.contains(&self)
    }
    /// 청크 Entities 에서 몹 목록에 끌어올 종류인지
    pub fn hostile(self) -> bool {
        matches!(self, Kind::Creeper | Kind::Skeleton | Kind::Spider | Kind::Zombie | Kind::Enderman | Kind::Slime | Kind::CaveSpider | Kind::Silverfish | Kind::Endermite | Kind::PigZombie | Kind::LavaSlime | Kind::Blaze | Kind::Ghast | Kind::Guardian | Kind::Wither) || self.only_1122() || matches!(self, Kind::M16(_))
    }
    /// 슬라임 몸 (wb: 슬라임·마그마 큐브)
    pub fn slimy(self) -> bool {
        matches!(self, Kind::Slime | Kind::LavaSlime)
    }
    /// wc 거미 계열 (벽 타기·거미줄·메타 16)
    pub fn spider(self) -> bool {
        matches!(self, Kind::Spider | Kind::CaveSpider)
    }
    /// pw.c ARTHROPOD (살충 인챈트)
    pub fn arthropod(self) -> bool {
        matches!(self, Kind::Spider | Kind::CaveSpider | Kind::Silverfish | Kind::Endermite)
    }
    /// pt.b 동물 (EntityAnimal = 평화 몹 상한 10)
    pub fn animal(self) -> bool {
        matches!(self, Kind::Pig | Kind::Sheep | Kind::Cow | Kind::Chicken | Kind::Wolf | Kind::Mooshroom | Kind::Ocelot | Kind::Rabbit | Kind::Horse | Kind::PolarBear | Kind::Llama | Kind::Parrot) || matches!(self, Kind::M16(n) if n.animal())
    }
    /// EntityMob (vv): 평화로움에서 사라짐, 빛 검사 (슬라임은 ps 바로 아래라 아님)
    pub fn is_monster(self) -> bool {
        matches!(self, Kind::Creeper | Kind::Skeleton | Kind::Spider | Kind::Zombie | Kind::Enderman | Kind::CaveSpider | Kind::Silverfish | Kind::Endermite | Kind::PigZombie | Kind::Blaze | Kind::Witch | Kind::Guardian | Kind::Wither | Kind::Giant | Kind::Vindicator | Kind::Evoker | Kind::Vex | Kind::Illusioner) || matches!(self, Kind::M16(n) if n.monster())
    }
    /// tq EntityGolem (낙하 피해 없음, 안 사라짐, 소리 "none")
    pub fn golem(self) -> bool {
        matches!(self, Kind::IronGolem | Kind::SnowGolem)
    }
    /// vq IMob (철 골렘·눈 골렘이 노리는 것). 슬라임도 IMob
    pub fn imob(self) -> bool {
        // adi 셜커는 zz(골렘) 이지만 acw(IMob) 를 이음
        self.is_monster() || self.slimy() || self == Kind::Ghast || self == Kind::Shulker || matches!(self, Kind::M16(n) if n.enemy())
    }
    /// ---- isrv12b ---- aco AbstractIllager (vu.d ILLAGER — 서로 같은 편)
    pub fn illager(self) -> bool {
        matches!(self, Kind::Vindicator | Kind::Evoker | Kind::Illusioner)
    }
    /// 어른 크기 (너비, 높이)
    pub fn size(self) -> (f32, f32) {
        match self {
            Kind::Creeper => (0.6, 1.8),
            Kind::Skeleton => (0.6, 1.95),
            Kind::Spider => (1.4, 0.9),
            Kind::Zombie => (0.6, 1.95),
            Kind::Slime => (0.51000005, 0.51000005),
            Kind::Enderman => (0.6, 2.9),
            Kind::Pig => (0.9, 0.9),
            Kind::Sheep => (0.9, 1.3),
            Kind::Cow => (0.9, 1.3),
            Kind::Chicken => (0.4, 0.7),
            Kind::Wolf => (0.6, 0.8),
            Kind::CaveSpider => (0.7, 0.5),
            Kind::Silverfish | Kind::Endermite => (0.4, 0.3),
            Kind::Mooshroom => (0.9, 1.3),
            // ---- bug1165 ---- 1.16.5 aqe.aD squid 는 a(0.8F, 0.8F) (1.8 tf 0.95)
            Kind::Squid if crate::flat::on() => (0.8, 0.8),
            Kind::Squid => (0.95, 0.95),
            Kind::Bat => (0.5, 0.9),
            Kind::IronGolem => (1.4, 2.9),
            Kind::SnowGolem => (0.7, 1.9),
            Kind::Villager => (0.6, 1.8),
            Kind::PigZombie => (0.6, 1.95),
            Kind::LavaSlime => (0.51000005, 0.51000005),
            Kind::Blaze => (0.6, 1.8),
            Kind::Ghast => (4.0, 4.0),
            Kind::Witch => (0.6, 1.95),
            Kind::Ocelot | Kind::Rabbit => (0.6, 0.7),
            Kind::Horse => (1.4, 1.6),
            // vt(0.85,0.85) / uk(0.9,3.5). 엘더 크기는 guardian::size
            Kind::Guardian => (0.85, 0.85),
            Kind::Wither => (0.9, 3.5),
            // vs: pk 기본 (0.6, 1.8) × 6
            Kind::Giant => (0.6 * 6.0, 1.8 * 6.0),
            // adi(1,1) · aae(1.3,1.4) · aas(0.9,1.87) · adq/acx/adc(0.6,1.95) · adp(0.4,0.8) · aac(0.5,0.9)
            Kind::Shulker => (1.0, 1.0),
            Kind::PolarBear => (1.3, 1.4),
            Kind::Llama => (0.9, 1.87),
            Kind::Vindicator | Kind::Evoker | Kind::Illusioner => (0.6, 1.95),
            Kind::Vex => (0.4, 0.8),
            Kind::Parrot => (0.5, 0.9),
            // 정의 크기는 Mob::refresh_size 가 Extra::V5 에서 (pk 기본)
            Kind::V5 => (0.6, 1.8),
            Kind::M16(n) => n.size(),
        }
    }
    pub fn attrs(self) -> Attrs {
        // ps.aX: follow 16, pr.aX: 체력 20 넉백 0 속도 0.7, vv.aX: 공격력 2 등록
        let mut a = Attrs { max_health: 20.0, follow: 16.0, kb_resist: 0.0, speed: 0.7, attack: 2.0 };
        match self {
            Kind::Zombie => {
                a.follow = 35.0;
                a.speed = 0.23000000417232513;
                a.attack = 3.0;
            }
            Kind::Creeper | Kind::Skeleton => a.speed = 0.25,
            Kind::Spider => {
                a.max_health = 16.0;
                a.speed = 0.30000001192092896;
            }
            Kind::Enderman => {
                a.max_health = 40.0;
                a.speed = 0.30000001192092896;
                a.attack = 7.0;
                a.follow = 64.0;
            }
            Kind::Slime => {
                // 크기에 따라 다시 정함 (wb.a(int) setSlimeSize)
                a.max_health = 1.0;
                a.speed = 0.30000001192092896;
            }
            Kind::Pig => {
                a.max_health = 10.0;
                a.speed = 0.25;
            }
            Kind::Cow => {
                a.max_health = 10.0;
                a.speed = 0.20000000298023224;
            }
            Kind::Sheep => {
                a.max_health = 8.0;
                a.speed = 0.23000000417232513;
            }
            Kind::Chicken => {
                a.max_health = 4.0;
                a.speed = 0.25;
            }
            Kind::Wolf => {
                a.max_health = 8.0;
                a.speed = 0.30000001192092896;
                // ua.aX 는 2.0 이지만 생성자 끝 m(false) 가 4.0 으로 덮는다
                a.attack = 4.0;
            }
            Kind::CaveSpider => {
                a.max_health = 12.0;
                a.speed = 0.30000001192092896;
            }
            Kind::Silverfish => {
                a.max_health = 8.0;
                a.speed = 0.25;
                a.attack = 1.0;
            }
            Kind::Endermite => {
                a.max_health = 8.0;
                a.speed = 0.25;
                a.attack = 2.0;
            }
            Kind::Mooshroom => {
                a.max_health = 10.0;
                a.speed = 0.20000000298023224;
            }
            Kind::Squid => a.max_health = 10.0,
            Kind::Bat => a.max_health = 6.0,
            Kind::IronGolem => {
                a.max_health = 100.0;
                a.speed = 0.25;
            }
            Kind::SnowGolem => {
                a.max_health = 4.0;
                a.speed = 0.20000000298023224;
            }
            Kind::Villager => a.speed = 0.5,
            // vw.aX: we (따라가기 35) 다음 속도 0.23·공격 5
            Kind::PigZombie => {
                a.follow = 35.0;
                a.speed = 0.23000000417232513;
                a.attack = 5.0;
            }
            // vu.aX: 속도 0.2 (크기에 따라 wb.a(int) 가 다시 정함)
            Kind::LavaSlime => {
                a.max_health = 1.0;
                a.speed = 0.20000000298023224;
            }
            // vl.aX: 공격 6, 속도 0.23, 따라가기 48
            Kind::Blaze => {
                a.attack = 6.0;
                a.speed = 0.23000000417232513;
                a.follow = 48.0;
            }
            // vr.aX: 체력 10, 따라가기 100
            Kind::Ghast => {
                a.max_health = 10.0;
                a.follow = 100.0;
            }
            // wd.aX: 체력 26, 속도 0.25
            Kind::Witch => {
                a.max_health = 26.0;
                a.speed = 0.25;
            }
            // ts.aX: 체력 10, 속도 0.3 / tu.aX: 같음
            Kind::Ocelot | Kind::Rabbit => {
                a.max_health = 10.0;
                a.speed = 0.30000001192092896;
                a.attack = 3.0;
            }
            // tp.aX: 체력 53, 속도 0.225 (능력치는 initial_spawn 에서 다시)
            Kind::Horse => {
                a.max_health = 53.0;
                a.speed = 0.22500000500679016;
            }
            // vt.aX: 공격 6, 속도 0.5, 따라가기 16, 체력 30 (엘더는 guardian::set_elder 가 덮음)
            Kind::Guardian => {
                a.max_health = 30.0;
                a.speed = 0.5;
                a.attack = 6.0;
            }
            // uk.aX: 체력 300, 속도 0.6, 따라가기 40 (공격 2 는 vv 기본)
            Kind::Wither => {
                a.max_health = 300.0;
                a.speed = 0.6;
                a.follow = 40.0;
            }
            // vs.aX: 체력 100, 속도 0.5, 공격 50
            Kind::Giant => {
                a.max_health = 100.0;
                a.speed = 0.5;
                a.attack = 50.0;
            }
            // ---- isrv12b ---- adi.bM 30 · aae.bM 30/따라가기 20/속도 0.25/공격 6 · aas(aao) 따라가기 40 (체력·속도는 m12 가 다시)
            // adq 0.35/12/24/5 · acx 0.5/12/24 · adc 0.5/18/32 · adp 14/공격 4 · aac 6/날기 0.4/속도 0.2
            Kind::Shulker => a.max_health = 30.0,
            Kind::PolarBear => {
                a.max_health = 30.0;
                a.follow = 20.0;
                a.speed = 0.25;
                a.attack = 6.0;
            }
            Kind::Llama => {
                a.max_health = 15.0;
                a.follow = 40.0;
                a.speed = 0.175;
            }
            Kind::Vindicator => {
                a.speed = 0.35f32 as f64;
                a.follow = 12.0;
                a.max_health = 24.0;
                a.attack = 5.0;
            }
            Kind::Evoker => {
                a.speed = 0.5;
                a.follow = 12.0;
                a.max_health = 24.0;
            }
            Kind::Illusioner => {
                a.speed = 0.5;
                a.follow = 18.0;
                a.max_health = 32.0;
            }
            Kind::Vex => {
                a.max_health = 14.0;
                a.attack = 4.0;
            }
            Kind::Parrot => {
                a.max_health = 6.0;
                a.speed = 0.2f32 as f64;
            }
            // 정의 값은 v5::ent::new_mob 이 덮는다
            Kind::V5 => {}
            Kind::M16(n) => return n.attrs(),
        }
        a
    }
    /// 눈 높이 (pk.aS getEyeHeight = 높이 × 0.85, 덮어쓴 것만 따로. 아기 좀비 -0.81 은 호출자가)
    pub fn eye(self, height: f32) -> f32 {
        match self {
            Kind::Enderman => 2.55,
            Kind::Spider => 0.65,
            Kind::Sheep => 0.95 * height,
            Kind::Wolf => height * 0.8,
            // wa.aS: 위더 (키 2.535) 는 pk 기본 키×0.85
            Kind::Skeleton => if height > 2.0 { height * 0.85 } else { 1.74 },
            Kind::Zombie | Kind::PigZombie => 1.74,
            Kind::Ghast => 2.6,
            Kind::LavaSlime => 0.625 * height,
            Kind::Chicken | Kind::Cow | Kind::Mooshroom => height,
            Kind::CaveSpider => 0.45,
            Kind::Silverfish | Kind::Endermite => 0.1,
            Kind::Squid | Kind::Bat => height * 0.5,
            Kind::SnowGolem => 1.7,
            Kind::Villager => 1.62,
            Kind::Witch => 1.62,
            Kind::Horse => height,
            Kind::Slime => 0.625 * height,
            // vt.aS: 높이 × 0.5 / uk: 기본 (3.5×0.85 = 2.975)
            Kind::Guardian => height * 0.5,
            // vs.aS
            Kind::Giant => 10.440001,
            // adi.by 0.5 · aac.by 키×0.6 · aco 계열은 vg 기본 (키×0.85)
            Kind::Shulker => 0.5,
            Kind::Parrot => height * 0.6,
            Kind::M16(n) => n.eye(height),
            _ => height * 0.85,
        }
    }
    /// ps.z getLivingSound
    pub fn living_sound(self) -> Option<&'static str> {
        Some(match self {
            Kind::Zombie => "mob.zombie.say",
            Kind::Skeleton => "mob.skeleton.say",
            Kind::Spider => "mob.spider.say",
            Kind::Enderman => "mob.endermen.idle",
            Kind::Pig => "mob.pig.say",
            Kind::Cow => "mob.cow.say",
            Kind::Sheep => "mob.sheep.say",
            Kind::Chicken => "mob.chicken.say",
            Kind::Wolf => "mob.wolf.bark",
            Kind::CaveSpider => "mob.spider.say",
            Kind::Silverfish | Kind::Endermite => "mob.silverfish.say",
            Kind::Mooshroom => "mob.cow.say",
            Kind::Bat => "mob.bat.idle",
            Kind::Villager => "mob.villager.idle",
            // 골렘 "none" 은 클라에 없는 소리라 보내지 않는다
            // tq.z: 골렘은 "none" (그대로 보낸다 — 정품도 S29 "none")
            Kind::IronGolem | Kind::SnowGolem => "none",
            Kind::PigZombie => "mob.zombiepig.zpig",
            Kind::Blaze => "mob.blaze.breathe",
            Kind::Ghast => "mob.ghast.moan",
            // 마녀·길들지 않은 오셀롯은 소리 없음 (more2 가 종류별로 다시)
            Kind::Witch | Kind::Ocelot => return None,
            Kind::Rabbit => "mob.rabbit.idle",
            Kind::Horse => "mob.horse.idle",
            // vt.z: 땅이면 land.idle, 물이면 (엘더) elder.idle / idle — living.rs 가 guardian::living_sound 로 다시 고른다
            Kind::Guardian => "mob.guardian.idle",
            Kind::Wither => "mob.wither.idle",
            // vs 는 z() 를 안 덮음 → ps.z null
            Kind::Giant => return None,
            // 정의 living_sound (living.rs)
            Kind::V5 => return None,
            Kind::M16(n) => return n.ambient(),
            Kind::Creeper | Kind::Slime | Kind::Squid | Kind::LavaSlime => return None,
            // ---- isrv12b ---- 1.12 이름 그대로 (와이어 sound.rs 가 1.12 이름은 그대로 번호로). 아기 북극곰·닫힌 셜커 등은 m12::living_sound
            Kind::Shulker => "entity.shulker.ambient",
            Kind::PolarBear => "entity.polar_bear.ambient",
            Kind::Llama => "entity.llama.ambient",
            Kind::Vindicator => "entity.vindication_illager.ambient",
            Kind::Evoker => "entity.evocation_illager.ambient",
            Kind::Vex => "entity.vex.ambient",
            Kind::Parrot => "entity.parrot.ambient",
            Kind::Illusioner => "entity.illusion_illager.ambient",
        })
    }
    /// pr.bo getHurtSound
    pub fn hurt_sound(self, big_slime: bool) -> &'static str {
        match self {
            Kind::Zombie => "mob.zombie.hurt",
            Kind::Skeleton => "mob.skeleton.hurt",
            Kind::Spider => "mob.spider.say",
            Kind::Creeper => "mob.creeper.say",
            Kind::Enderman => "mob.endermen.hit",
            Kind::Slime => {
                if big_slime {
                    "mob.slime.big"
                } else {
                    "mob.slime.small"
                }
            }
            Kind::Pig => "mob.pig.say",
            Kind::Cow => "mob.cow.hurt",
            Kind::Sheep => "mob.sheep.say",
            Kind::Chicken => "mob.chicken.hurt",
            Kind::Wolf => "mob.wolf.hurt",
            Kind::CaveSpider => "mob.spider.say",
            Kind::Silverfish | Kind::Endermite => "mob.silverfish.hit",
            Kind::Mooshroom => "mob.cow.hurt",
            Kind::Squid => "",
            Kind::SnowGolem => "none",
            Kind::Bat => "mob.bat.hurt",
            Kind::IronGolem => "mob.irongolem.hit",
            Kind::Villager => "mob.villager.hit",
            Kind::PigZombie => "mob.zombiepig.zpighurt",
            Kind::LavaSlime => Kind::Slime.hurt_sound(big_slime),
            Kind::Blaze => "mob.blaze.hit",
            Kind::Ghast => "mob.ghast.scream",
            Kind::Witch => "",
            Kind::Ocelot => "mob.cat.hitt",
            Kind::Rabbit => "mob.rabbit.hurt",
            Kind::Horse => "mob.horse.hit",
            // vt.bo / uk.bo (땅이면 land.hurt, 엘더면 elder.hurt — guardian::hurt_sound)
            Kind::Guardian => "mob.guardian.hit",
            Kind::Wither => "mob.wither.hurt",
            // vv.bo
            Kind::Giant => "game.hostile.hurt",
            // pr.bo (정의 hurt_sound 는 living.rs 가)
            Kind::V5 => "game.neutral.hurt",
            Kind::M16(n) => n.hurt(),
            Kind::Shulker => "entity.shulker.hurt",
            Kind::PolarBear => "entity.polar_bear.hurt",
            Kind::Llama => "entity.llama.hurt",
            Kind::Vindicator => "entity.vindication_illager.hurt",
            Kind::Evoker => "entity.evocation_illager.hurt",
            Kind::Vex => "entity.vex.hurt",
            Kind::Parrot => "entity.parrot.hurt",
            Kind::Illusioner => "entity.illusion_illager.hurt",
        }
    }
    /// pr.bp getDeathSound
    pub fn death_sound(self, big_slime: bool) -> &'static str {
        match self {
            Kind::Zombie => "mob.zombie.death",
            Kind::Skeleton => "mob.skeleton.death",
            Kind::Spider => "mob.spider.death",
            Kind::Creeper => "mob.creeper.death",
            Kind::Enderman => "mob.endermen.death",
            Kind::Slime => self.hurt_sound(big_slime),
            Kind::Pig => "mob.pig.death",
            Kind::Cow => "mob.cow.hurt",
            Kind::Sheep => "mob.sheep.say",
            Kind::Chicken => "mob.chicken.hurt",
            Kind::Wolf => "mob.wolf.death",
            Kind::CaveSpider => "mob.spider.death",
            Kind::Silverfish | Kind::Endermite => "mob.silverfish.kill",
            Kind::Mooshroom => "mob.cow.hurt",
            Kind::Squid => "",
            Kind::SnowGolem => "none",
            Kind::Bat => "mob.bat.death",
            Kind::IronGolem => "mob.irongolem.death",
            Kind::Villager => "mob.villager.death",
            Kind::PigZombie => "mob.zombiepig.zpigdeath",
            Kind::LavaSlime => Kind::Slime.hurt_sound(big_slime),
            Kind::Blaze => "mob.blaze.death",
            Kind::Ghast => "mob.ghast.death",
            Kind::Witch => "",
            Kind::Ocelot => "mob.cat.hitt",
            Kind::Rabbit => "mob.rabbit.death",
            Kind::Horse => "mob.horse.death",
            Kind::Guardian => "mob.guardian.death",
            Kind::Wither => "mob.wither.death",
            // vv.bp
            Kind::Giant => "game.hostile.die",
            Kind::V5 => "game.neutral.die",
            Kind::M16(n) => n.death(),
            Kind::Shulker => "entity.shulker.death",
            Kind::PolarBear => "entity.polar_bear.death",
            Kind::Llama => "entity.llama.death",
            Kind::Vindicator => "entity.vindication_illager.death",
            Kind::Evoker => "entity.evocation_illager.death",
            Kind::Vex => "entity.vex.death",
            Kind::Parrot => "entity.parrot.death",
            Kind::Illusioner => "entity.illusion_illager.death",
        }
    }
    /// ps.w getTalkInterval (동물 120, 나머지 80)
    pub fn talk_interval(self) -> i32 {
        if let Kind::M16(n) = self {
            return n.talk_interval();
        }
        if self.animal() || self.golem() || self == Kind::Squid {
            120
        } else if self == Kind::Guardian {
            // vt.w() = 160
            160
        } else {
            80
        }
    }
    /// 번역 키 (죽음 메시지 "death.attack.mob")
    pub fn lang(self) -> String {
        if let Kind::M16(n) = self {
            return format!("entity.minecraft.{}", n.name());
        }
        format!("entity.{}.name", self.name())
    }
}
