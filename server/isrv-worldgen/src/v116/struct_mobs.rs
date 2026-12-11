//! 1.16.5 구조물 초기 몹 생성 도우미 — 마녀 오두막(마녀·검은 고양이), 약탈자 전초기지(약탈자),
//! 보루 잔해(피글린 야수·피글린), 마을(주민·철 골렘), 그리고 구조물 틀(.nbt) `entities` 변환.

use crate::structure::endcity::EntSpawn;
use crate::structure::template::Nbt as SNbt;

use super::deco::P;
use super::template::{self as tp, EntInfo, Mirror, Rot};
use super::R;

/// 구조물 초기 몹 `EntSpawn` 빌더 (`PersistenceRequired: 1b` 기본 지원)
pub fn ent_spawn(id: &str, x: f64, y: f64, z: f64, yaw: f32, persistent: bool, mut extra: Vec<(String, SNbt)>) -> EntSpawn {
    if persistent && !extra.iter().any(|(k, _)| k == "PersistenceRequired") {
        extra.push(("PersistenceRequired".into(), SNbt::Byte(1)));
    }
    EntSpawn { id: id.into(), x, y, z, yaw, pitch: 0.0, nbt: SNbt::Compound(extra) }
}

/// 마녀 오두막(crw SwampHutPiece) 초기 검은 고양이 (`CatType: 10`, `PersistenceRequired: 1b`)
pub fn swamp_hut_cat(x: i32, y: i32, z: i32) -> EntSpawn {
    ent_spawn(
        "minecraft:cat",
        x as f64 + 0.5,
        y as f64,
        z as f64 + 0.5,
        0.0,
        true,
        vec![("CatType".into(), SNbt::Int(10))],
    )
}

/// 약탈자 전초기지(ckj PillagerOutpost) 초기 수비 약탈자 2~3마리 (첫 마리는 순찰 대장 `PatrolLeader: 1b`)
pub fn pillager_outpost_mobs(x: i32, y: i32, z: i32, r: &mut R) -> Vec<EntSpawn> {
    let count = 2 + r.next_int(2); // 2~3마리
    let mut out = Vec::with_capacity(count as usize);
    for i in 0..count {
        let ox = (r.next_int(7) - 3) as f64;
        let oz = (r.next_int(7) - 3) as f64;
        let yaw = r.next_float() * 360.0;
        let mut extra = Vec::new();
        if i == 0 {
            extra.push(("PatrolLeader".into(), SNbt::Byte(1)));
            extra.push(("Patrolling".into(), SNbt::Byte(1)));
        }
        out.push(ent_spawn("minecraft:pillager", x as f64 + 0.5 + ox, y as f64, z as f64 + 0.5 + oz, yaw, true, extra));
    }
    out
}

/// 보루 잔해(cio BastionRemnant) 초기 피글린 야수 + 피글린 (틀 엔티티가 없을 때 폴백 또는 직접 호출용)
pub fn bastion_initial_mobs(x: i32, y: i32, z: i32, r: &mut R) -> Vec<EntSpawn> {
    let mut out = Vec::with_capacity(4);
    for i in 0..2 {
        let ox = (i * 2 - 1) as f64;
        let yaw = r.next_float() * 360.0;
        out.push(ent_spawn("minecraft:piglin_brute", x as f64 + 0.5 + ox, y as f64, z as f64 + 0.5, yaw, true, Vec::new()));
    }
    for i in 0..2 {
        let oz = (i * 2 - 1) as f64;
        let yaw = r.next_float() * 360.0;
        out.push(ent_spawn("minecraft:piglin", x as f64 + 0.5, y as f64, z as f64 + 0.5 + oz, yaw, true, Vec::new()));
    }
    out
}

/// 마을(clg Village) 초기 주민 + 철 골렘 (틀 엔티티가 없을 때 폴백 또는 직접 호출용)
pub fn village_initial_mobs(x: i32, y: i32, z: i32) -> Vec<EntSpawn> {
    vec![
        ent_spawn("minecraft:villager", x as f64 + 0.5, y as f64, z as f64 + 0.5, 0.0, true, Vec::new()),
        ent_spawn("minecraft:iron_golem", x as f64 + 2.5, y as f64, z as f64 + 0.5, 0.0, true, Vec::new()),
    ]
}

/// 구조물 틀(.nbt) `entities` 항목 하나 → 세계 좌표 `EntSpawn` (ctb.a placeEntities)
pub fn from_template_entity(e: &EntInfo, origin: P, rot: Rot, mirror: Mirror, pivot: P, terrain_y: Option<i32>) -> EntSpawn {
    let (tx, ty, tz) = tp::transform_pos_f64(e.pos, rot, mirror, pivot);
    let x = tx + origin.0 as f64;
    let y = match terrain_y {
        Some(hy) => hy as f64 + e.pos.1.fract(),
        None => ty + origin.1 as f64,
    };
    let z = tz + origin.2 as f64;
    let mut nbt = e.nbt.clone();
    if let SNbt::Compound(ref mut fields) = nbt {
        if !fields.iter().any(|(k, _)| k == "PersistenceRequired") {
            fields.push(("PersistenceRequired".into(), SNbt::Byte(1)));
        }
    }
    let rot_yaw = match rot {
        Rot::None => 0.0f32,
        Rot::Cw90 => 90.0,
        Rot::Cw180 => 180.0,
        Rot::Ccw90 => 270.0,
    };
    EntSpawn { id: e.id.clone(), x, y, z, yaw: rot_yaw, pitch: 0.0, nbt }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swamp_hut_cat_is_persistent_black_cat() {
        let cat = swamp_hut_cat(10, 65, -20);
        assert_eq!(cat.id, "minecraft:cat");
        assert_eq!((cat.x, cat.y, cat.z), (10.5, 65.0, -19.5));
        assert_eq!(cat.nbt.get("CatType").and_then(|v| v.int()), Some(10));
        assert_eq!(cat.nbt.get("PersistenceRequired").and_then(|v| v.int()), Some(1));
    }

    #[test]
    fn pillager_outpost_spawns_leader_and_defenders() {
        let mut r = R::new(42);
        let mobs = pillager_outpost_mobs(100, 70, 200, &mut r);
        assert!((2..=3).contains(&mobs.len()));
        assert!(mobs.iter().all(|m| m.id == "minecraft:pillager"));
        assert!(mobs.iter().all(|m| m.nbt.get("PersistenceRequired").and_then(|v| v.int()) == Some(1)));
        assert_eq!(mobs[0].nbt.get("PatrolLeader").and_then(|v| v.int()), Some(1));
    }

    #[test]
    fn bastion_initial_mobs_include_piglin_brutes() {
        let mut r = R::new(99);
        let mobs = bastion_initial_mobs(0, 40, 0, &mut r);
        let brutes = mobs.iter().filter(|m| m.id == "minecraft:piglin_brute").count();
        let piglins = mobs.iter().filter(|m| m.id == "minecraft:piglin").count();
        assert_eq!(brutes, 2);
        assert_eq!(piglins, 2);
        assert!(mobs.iter().all(|m| m.nbt.get("PersistenceRequired").and_then(|v| v.int()) == Some(1)));
    }

    #[test]
    fn village_initial_mobs_include_villager_and_golem() {
        let mobs = village_initial_mobs(16, 64, 32);
        assert_eq!(mobs.len(), 2);
        assert_eq!(mobs[0].id, "minecraft:villager");
        assert_eq!(mobs[1].id, "minecraft:iron_golem");
    }

    #[test]
    fn template_entity_rotates_and_marks_persistent() {
        let info = EntInfo {
            pos: (2.5, 1.0, 3.5),
            block_pos: (2, 1, 3),
            id: "minecraft:piglin_brute".into(),
            nbt: SNbt::Compound(vec![("id".into(), SNbt::Str("minecraft:piglin_brute".into()))]),
        };
        let sp = from_template_entity(&info, (100, 33, 200), Rot::Cw90, Mirror::None, (0, 0, 0), None);
        assert_eq!(sp.id, "minecraft:piglin_brute");
        assert_eq!(sp.yaw, 90.0);
        assert_eq!(sp.y, 34.0);
        assert_eq!(sp.nbt.get("PersistenceRequired").and_then(|v| v.int()), Some(1));
    }
}
