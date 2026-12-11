//! 1.12.2 엔티티 이름 (1.11 에 바뀐 `minecraft:소문자` 등록 이름 — 정품 vi EntityList.a(번호, "이름", 클래스, "옛 이름"))
//! → isrv 가 쓰는 1.8.9 저장 이름 + 1.11 에 갈라진 종류를 나타내는 NBT 한 칸.
//! `/summon` 은 1.12 정품처럼 이 이름만 받는다 (1.12 nf ResourceLocation 이 소문자로 바꾸므로 `Zombie` 는 `zombie` 로 통하지만
//! `PigZombie`·`EntityHorse` 같은 옛 이름은 「소환 실패」).

use crate::nbt::Tag;

/// (1.12 이름, 1.8.9 저장 이름, 갈라진 종류 NBT)
const TABLE: &[(&str, &str, Option<(&str, i32)>)] = &[
    ("item", "Item", None),
    ("xp_orb", "XPOrb", None),
    ("elder_guardian", "Guardian", Some(("Elder", 1))),
    ("wither_skeleton", "Skeleton", Some(("SkeletonType", 1))),
    // 스트레이·허스크: isrv 몹 변종 (mob/store.rs — 1.10 꼴 SkeletonType 2 · ZombieType 6)
    ("stray", "Skeleton", Some(("SkeletonType", 2))),
    ("egg", "ThrownEgg", None),
    ("leash_knot", "LeashKnot", None),
    ("painting", "Painting", None),
    ("arrow", "Arrow", None),
    // ---- fix12s-mob ---- aeu (1.9~1.10 저장 이름 SpectralArrow)
    ("spectral_arrow", "SpectralArrow", None),
    ("snowball", "Snowball", None),
    ("fireball", "Fireball", None),
    ("small_fireball", "SmallFireball", None),
    ("ender_pearl", "ThrownEnderpearl", None),
    ("eye_of_ender_signal", "EyeOfEnderSignal", None),
    ("potion", "ThrownPotion", None),
    ("xp_bottle", "ThrownExpBottle", None),
    ("item_frame", "ItemFrame", None),
    ("wither_skull", "WitherSkull", None),
    ("tnt", "PrimedTnt", None),
    ("falling_block", "FallingSand", None),
    ("fireworks_rocket", "FireworksRocketEntity", None),
    ("husk", "Zombie", Some(("ZombieType", 6))),
    ("zombie_villager", "Zombie", Some(("IsVillager", 1))),
    ("skeleton_horse", "EntityHorse", Some(("Type", 4))),
    ("zombie_horse", "EntityHorse", Some(("Type", 3))),
    ("armor_stand", "ArmorStand", None),
    ("donkey", "EntityHorse", Some(("Type", 1))),
    ("mule", "EntityHorse", Some(("Type", 2))),
    ("commandblock_minecart", "MinecartCommandBlock", None),
    ("boat", "Boat", None),
    ("minecart", "MinecartRideable", None),
    ("chest_minecart", "MinecartChest", None),
    ("furnace_minecart", "MinecartFurnace", None),
    ("tnt_minecart", "MinecartTNT", None),
    ("hopper_minecart", "MinecartHopper", None),
    ("spawner_minecart", "MinecartSpawner", None),
    ("creeper", "Creeper", None),
    ("skeleton", "Skeleton", None),
    ("spider", "Spider", None),
    ("giant", "Giant", None),
    ("zombie", "Zombie", None),
    ("slime", "Slime", None),
    ("ghast", "Ghast", None),
    ("zombie_pigman", "PigZombie", None),
    ("enderman", "Enderman", None),
    ("cave_spider", "CaveSpider", None),
    ("silverfish", "Silverfish", None),
    ("blaze", "Blaze", None),
    ("magma_cube", "LavaSlime", None),
    ("ender_dragon", "EnderDragon", None),
    ("wither", "WitherBoss", None),
    ("bat", "Bat", None),
    ("witch", "Witch", None),
    ("endermite", "Endermite", None),
    ("guardian", "Guardian", None),
    ("pig", "Pig", None),
    ("sheep", "Sheep", None),
    ("cow", "Cow", None),
    ("chicken", "Chicken", None),
    ("squid", "Squid", None),
    ("wolf", "Wolf", None),
    ("mooshroom", "MushroomCow", None),
    ("snowman", "SnowMan", None),
    ("ocelot", "Ozelot", None),
    ("villager_golem", "VillagerGolem", None),
    ("horse", "EntityHorse", Some(("Type", 0))),
    ("rabbit", "Rabbit", None),
    ("villager", "Villager", None),
    ("ender_crystal", "EnderCrystal", None),
    ("lightning_bolt", "LightningBolt", None),
    // ---- isrv12b ---- 1.12 몹 (mob/m12.rs, 옛 이름 = vi 넷째 인자)
    ("shulker", "Shulker", None),
    ("polar_bear", "PolarBear", None),
    ("llama", "Llama", None),
    ("vindication_illager", "VindicationIllager", None),
    ("evocation_illager", "EvocationIllager", None),
    ("vex", "Vex", None),
    ("parrot", "Parrot", None),
    ("illusion_illager", "IllusionIllager", None),
    ("shulker_bullet", "ShulkerBullet", None),
    ("llama_spit", "LlamaSpit", None),
    ("dragon_fireball", "DragonFireball", None),
];

/// ---- isrv12b ---- vi 등록 번호 ↔ 1.12 이름 (몹만 — 생성 알 383 의 손상값 ↔ EntityTag.id)
pub const NUMS: &[(i32, &str)] = &[
    (4, "elder_guardian"), (5, "wither_skeleton"), (6, "stray"), (23, "husk"), (27, "zombie_villager"), (28, "skeleton_horse"), (29, "zombie_horse"),
    (31, "donkey"), (32, "mule"), (34, "evocation_illager"), (35, "vex"), (36, "vindication_illager"), (37, "illusion_illager"),
    (50, "creeper"), (51, "skeleton"), (52, "spider"), (53, "giant"), (54, "zombie"), (55, "slime"), (56, "ghast"), (57, "zombie_pigman"), (58, "enderman"),
    (59, "cave_spider"), (60, "silverfish"), (61, "blaze"), (62, "magma_cube"), (63, "ender_dragon"), (64, "wither"), (65, "bat"), (66, "witch"),
    (67, "endermite"), (68, "guardian"), (69, "shulker"), (90, "pig"), (91, "sheep"), (92, "cow"), (93, "chicken"), (94, "squid"), (95, "wolf"),
    (96, "mooshroom"), (97, "snowman"), (98, "ocelot"), (99, "villager_golem"), (100, "horse"), (101, "rabbit"), (102, "polar_bear"), (103, "llama"),
    (105, "parrot"), (120, "villager"),
];

pub fn num_name(n: i32) -> Option<&'static str> {
    NUMS.iter().find(|(k, _)| *k == n).map(|(_, s)| *s)
}
pub fn name_num(name: &str) -> Option<i32> {
    let n = name.to_ascii_lowercase();
    let n = n.strip_prefix("minecraft:").unwrap_or(&n).to_string();
    NUMS.iter().find(|(_, s)| *s == n).map(|(k, _)| *k)
}

/// ---- isrv12b ---- 저장 NBT(1.8.9 이름 + 종류 칸) → 1.12 등록 이름 (발전 과제 엔티티 조건 bc.a 의 vi.a(vg, nf) isMatchingName)
pub fn name_of_saved(t: &crate::nbt::Compound) -> Option<&'static str> {
    let id = t.str("id");
    // 종류 칸이 맞는 줄 먼저 (wither_skeleton 은 Skeleton + SkeletonType 1), 그다음 종류 칸 없는 줄
    TABLE
        .iter()
        .find(|(_, old, ex)| *old == id && ex.is_some_and(|(k, v)| t.int(k) == v as i64))
        .or_else(|| TABLE.iter().find(|(_, old, ex)| *old == id && ex.is_none()))
        .map(|(n, _, _)| *n)
}

/// 1.12 전용 엔티티 (1.8 저장 경로 대신 cmd_item.rs only12 갈래에서 직접 생성)
pub const MISSING: &[&str] = &["area_effect_cloud", "shulker_bullet", "dragon_fireball", "evocation_fangs", "llama_spit"];

/// `/summon` 이름 → (1.8.9 저장 이름, 넣을 NBT). 정품 nf(String): `minecraft:` 없으면 붙이고 소문자로
pub fn entity(name: &str) -> Option<(&'static str, Option<(&'static str, Tag)>)> {
    let n = name.to_ascii_lowercase();
    let n = n.strip_prefix("minecraft:").unwrap_or(&n);
    let (_, old, extra) = TABLE.iter().find(|(k, _, _)| *k == n)?;
    Some((old, extra.map(|(k, v)| (k, if k == "Type" || k == "ZombieType" { Tag::Int(v) } else { Tag::Byte(v as i8) }))))
}

#[cfg(test)]
mod tests {
    #[test]
    fn names() {
        assert_eq!(super::entity("minecraft:husk").unwrap().0, "Zombie");
        assert_eq!(super::entity("Zombie").unwrap().0, "Zombie", "nf 가 소문자로");
        assert!(super::entity("PigZombie").is_none() && super::entity("EntityHorse").is_none(), "옛 이름은 실패");
        assert_eq!(super::entity("zombie_pigman").unwrap().0, "PigZombie");
        assert_eq!(super::entity("minecraft:shulker").unwrap().0, "Shulker");
        assert_eq!(super::entity("vindication_illager").unwrap().0, "VindicationIllager");
        assert_eq!(super::entity("shulker_bullet").unwrap().0, "ShulkerBullet");
        assert_eq!(super::entity("minecraft:llama_spit").unwrap().0, "LlamaSpit");
        assert_eq!(super::entity("dragon_fireball").unwrap().0, "DragonFireball");
        assert_eq!(super::num_name(69), Some("shulker"));
        assert_eq!(super::name_num("minecraft:polar_bear"), Some(102));
    }

    #[test]
    fn summon_1122_projectiles() {
        let mut srv = crate::server::test_server("v12summon_proj", 2);
        srv.props.ver = crate::ver::SrvVer::V1_12_2;
        crate::ver::set_current(crate::ver::SrvVer::V1_12_2);
        srv.world.load_chunk(0, 0);
        let r1 = crate::cmd_item::summon(&mut srv, None, (0.5, 65.0, 0.5), &["shulker_bullet"]);
        assert!(r1.iter().any(|s| s.contains("commands.summon.success")), "{r1:?}");
        let r2 = crate::cmd_item::summon(&mut srv, None, (0.5, 65.0, 0.5), &["llama_spit"]);
        assert!(r2.iter().any(|s| s.contains("commands.summon.success")), "{r2:?}");
        assert_eq!(srv.dims.here.proj12.len(), 2);
        let r3 = crate::cmd_item::summon(&mut srv, None, (0.5, 65.0, 0.5), &["dragon_fireball"]);
        assert!(r3.iter().any(|s| s.contains("commands.summon.success")), "{r3:?}");
        assert_eq!(srv.dims.here.fireballs.len(), 1);
        assert!(srv.dims.here.fireballs[0].dragon);
    }
}
