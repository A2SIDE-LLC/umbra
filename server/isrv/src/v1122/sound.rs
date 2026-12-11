//! 소리: 1.8.9 이름(isrv 게임 코드가 S29 에 싣는 것) → 1.12.2 SoundEvent 이름 → 번호 (qe 레지스트리 등록 순서).
//! 근거 (docs/lanes/isrv-v1122.md §6):
//! ① ExtendVERSION 표 `mods-examples/extendversion/src/sounds_1122.rs` (정품 sounds.json 파일 묶음이 한 짝만 맞는 것)
//! ② 클라 레인 docs/lanes/v1122.md §7.1 의 「첫째」 (두 버전 정품 코드의 같은 자리에서 대조) — 아래 `CODE`
//! ③ 1.12 에 같은 이름이 그대로 있으면 그대로.

mod ev {
    include!("../../../../mods-examples/extendversion/src/sounds_1122.rs");
}

/// docs/lanes/v1122.md §7.1 「첫째」 (코드 76 · 이름 5). 미확인 3개(random.click·mob.slime.big·mob.slime.small)는 뺐다.
const CODE: &[(&str, &str)] = &[
    ("dig.stone", "block.stone.break"),
    ("dig.wood", "block.wood.break"),
    ("dig.cloth", "block.cloth.break"),
    ("dig.grass", "block.grass.break"),
    ("dig.gravel", "block.gravel.break"),
    ("dig.sand", "block.sand.break"),
    ("dig.snow", "block.snow.break"),
    ("dig.glass", "block.glass.break"),
    ("step.stone", "block.stone.step"),
    ("step.wood", "block.wood.step"),
    ("step.cloth", "block.cloth.step"),
    ("step.grass", "block.grass.step"),
    ("step.gravel", "block.gravel.step"),
    ("step.sand", "block.sand.step"),
    ("step.snow", "block.snow.step"),
    ("step.ladder", "block.ladder.step"),
    ("random.anvil_land", "block.anvil.land"),
    ("game.player.hurt", "entity.player.hurt"),
    ("game.player.die", "entity.player.death"),
    ("game.player.hurt.fall.big", "entity.player.big_fall"),
    ("game.player.hurt.fall.small", "entity.player.small_fall"),
    ("game.player.swim", "entity.player.swim"),
    ("game.player.swim.splash", "entity.player.splash"),
    ("game.hostile.hurt", "entity.hostile.hurt"),
    ("game.hostile.die", "entity.hostile.death"),
    ("game.hostile.hurt.fall.big", "entity.hostile.big_fall"),
    ("game.hostile.hurt.fall.small", "entity.hostile.small_fall"),
    ("game.hostile.swim", "entity.hostile.swim"),
    ("game.hostile.swim.splash", "entity.hostile.splash"),
    ("game.neutral.hurt", "entity.generic.hurt"),
    ("game.neutral.die", "entity.generic.death"),
    ("game.neutral.hurt.fall.big", "entity.generic.big_fall"),
    ("game.neutral.hurt.fall.small", "entity.generic.small_fall"),
    ("game.neutral.swim", "entity.generic.swim"),
    ("game.neutral.swim.splash", "entity.generic.splash"),
    ("game.tnt.primed", "entity.tnt.primed"),
    ("creeper.primed", "entity.creeper.primed"),
    ("game.potion.smash", "entity.splash_potion.break"),
    ("item.fireCharge.use", "item.firecharge.use"),
    ("mob.ghast.fireball", "entity.ghast.shoot"),
    ("mob.zombie.woodbreak", "entity.zombie.break_door_wood"),
    ("random.door_open", "block.wooden_door.open"),
    ("random.door_close", "block.wooden_door.close"),
    ("random.bow", "entity.arrow.shoot"),
    ("random.bowhit", "entity.arrow.hit"),
    ("random.break", "entity.item.break"),
    ("random.chestopen", "block.chest.open"),
    ("random.chestclosed", "block.chest.close"),
    ("random.explode", "entity.generic.explode"),
    ("random.fizz", "entity.generic.extinguish_fire"),
    ("random.wood_click", "block.wood_button.click_on"),
    ("fire.fire", "block.fire.ambient"),
    ("ambient.cave.cave", "ambient.cave"),
    ("fireworks.largeBlast", "entity.firework.large_blast"),
    ("fireworks.largeBlast_far", "entity.firework.large_blast_far"),
    ("note.harp", "block.note.harp"),
    ("note.bass", "block.note.bass"),
    ("mob.cat.hitt", "entity.cat.hurt"),
    ("mob.chicken.hurt", "entity.chicken.hurt"),
    ("mob.chicken.plop", "entity.chicken.egg"),
    ("mob.cow.hurt", "entity.cow.hurt"),
    ("mob.pig.say", "entity.pig.ambient"),
    ("mob.sheep.say", "entity.sheep.ambient"),
    ("mob.sheep.shear", "entity.sheep.shear"),
    ("mob.spider.say", "entity.spider.ambient"),
    ("mob.zombie.step", "entity.zombie.step"),
    ("mob.enderdragon.growl", "entity.enderdragon.ambient"),
    ("mob.endermen.portal", "entity.endermen.teleport"),
    ("mob.guardian.flop", "entity.guardian.flop"),
    ("mob.guardian.idle", "entity.guardian.ambient"),
    ("mob.guardian.land.idle", "entity.guardian.ambient_land"),
    ("mob.guardian.land.hit", "entity.guardian.hurt_land"),
    ("mob.guardian.land.death", "entity.guardian.death_land"),
    ("mob.horse.donkey.idle", "entity.donkey.ambient"),
    ("mob.horse.donkey.hit", "entity.donkey.hurt"),
    ("mob.horse.donkey.death", "entity.donkey.death"),
    ("mob.horse.leather", "entity.horse.saddle"),
    ("mob.silverfish.say", "entity.silverfish.ambient"),
    ("mob.silverfish.hit", "entity.silverfish.hurt"),
    ("mob.silverfish.kill", "entity.silverfish.death"),
    ("mob.silverfish.step", "entity.silverfish.step"),
    ("random.click", "block.stone_button.click_on"),
    ("mob.slime.big", "entity.slime.squish"),
    ("mob.slime.small", "entity.small_slime.squish"),
    ("mob.chickenplop", "entity.donkey.chest"),
];

const SOUNDS_TXT: &str = include_str!("../../../../data/sounds1122.txt");

fn table() -> &'static std::collections::HashMap<&'static str, i32> {
    static T: std::sync::OnceLock<std::collections::HashMap<&'static str, i32>> = std::sync::OnceLock::new();
    T.get_or_init(|| SOUNDS_TXT.lines().enumerate().map(|(i, l)| (l.trim(), i as i32)).collect())
}

/// 1.12.2 이름의 번호 (qe.a 레지스트리)
pub fn id_of(name: &str) -> Option<i32> {
    table().get(name).copied()
}

/// 1.8.9 이름 → 1.12.2 이름. 못 찾으면 None
pub fn name_1122(old: &str) -> Option<&'static str> {
    if let Some(&(_, n)) = CODE.iter().find(|(o, _)| *o == old) {
        return Some(n);
    }
    if let Some(&(_, n)) = ev::ROWS.iter().find(|(o, _)| *o == old) {
        return (!n.is_empty()).then_some(n);
    }
    table().get_key_value(old).map(|(k, _)| *k)
}

/// ---- isrv12c ---- qg 이름 (qg.a(String) — 글자 그대로 찾음)
pub const CATEGORIES: [&str; 10] = ["master", "music", "record", "weather", "block", "hostile", "neutral", "player", "ambient", "voice"];

/// ---- isrv12c ---- dr CommandStopSound: stopsound <player> [source] [sound] → iw "MC|StopSound" (분류 · 소리 이름, 빈 글자 = 전부)
pub fn stopsound(srv: &mut crate::server::Server, me: Option<usize>, src: (f64, f64, f64), a: &[&str]) -> Vec<String> {
    use crate::cmd_tr::{err, ok, s, usage};
    if a.is_empty() || a.len() > 3 {
        return vec![usage("commands.stopsound.usage")];
    }
    let t = match crate::cmd_sel::one_player(srv, me, src, a[0]) {
        Ok(t) => t,
        Err(e) => return vec![e],
    };
    let mut cat = "";
    if a.len() >= 2 {
        let Some(c) = CATEGORIES.iter().find(|c| **c == a[1]) else {
            return vec![err("commands.stopsound.unknownSoundSource", &[s(a[1])])];
        };
        cat = c;
    }
    let sound = a.get(2).copied().unwrap_or("");
    let mut o = crate::proto::Out::id(0x18);
    o.string("MC|StopSound").string(cat).string(sound);
    srv.players[t].conn.send(super::wire::raw12(o));
    let name = srv.players[t].name.clone();
    if cat.is_empty() && sound.is_empty() {
        vec![ok("commands.stopsound.success.all", &[s(&name)])]
    } else if sound.is_empty() {
        vec![ok("commands.stopsound.success.soundSource", &[s(cat), s(&name)])]
    } else {
        vec![ok("commands.stopsound.success.individualSound", &[s(sound), s(cat), s(&name)])]
    }
}

/// SoundCategory (qg: 0 master 1 music 2 record 3 weather 4 block 5 hostile 6 neutral 7 player 8 ambient 9 voice).
/// 정품은 부르는 자리마다 정한다 — 여기선 이름 앞부분으로 고른다 (미확인, 음량 슬라이더에만 영향).
pub fn category(name: &str) -> i32 {
    const HOSTILE: &[&str] = &["zombie", "skeleton", "creeper", "spider", "enderman", "endermen", "blaze", "ghast", "witch", "slime", "magmacube", "silverfish", "endermite", "guardian", "elder_guardian", "wither", "enderdragon", "zombie_pig", "cave_spider", "hostile", "husk", "stray", "shulker", "vex", "evocation_illager", "vindication_illager", "illusion_illager", "small_slime", "wither_skeleton", "zombie_villager"];
    let mut it = name.split('.');
    match (it.next(), it.next()) {
        (Some("block"), _) => 4,
        (Some("weather"), _) => 3,
        (Some("ambient"), _) => 8,
        (Some("record"), _) => 2,
        (Some("music"), _) => 1,
        (Some("entity"), Some("player")) => 7,
        // ---- ely165 ---- 폭죽 로켓: 1.12 aem.B_ playSound(…, qf.bI, qg.i AMBIENT, 3, 1) · 1.16 bgh.j adq.ee adr.i 도 AMBIENT
        (Some("entity"), Some("firework" | "firework_rocket")) => 8,
        (Some("entity"), Some(m)) if HOSTILE.contains(&m) => 5,
        _ => 6,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names() {
        assert_eq!(id_of("ambient.cave"), Some(0));
        assert_eq!(name_1122("random.levelup"), Some("entity.player.levelup"));
        assert_eq!(name_1122("dig.stone"), Some("block.stone.break"));
        assert_eq!(name_1122("game.player.hurt"), Some("entity.player.hurt"));
        assert_eq!(name_1122("ambient.cave"), Some("ambient.cave"));
        assert_eq!(name_1122("random.click"), Some("block.stone_button.click_on"));
        assert_eq!(name_1122("mob.slime.big"), Some("entity.slime.squish"));
        assert_eq!(name_1122("mob.slime.small"), Some("entity.small_slime.squish"));
        assert_eq!(name_1122("mob.chickenplop"), Some("entity.donkey.chest"));
        assert_eq!(name_1122("mob.chicken.plop"), Some("entity.chicken.egg"));
        // 1.8.9 isrv 가 흔히 내는 소리는 전부 번호가 있어야 한다
        for n in ["random.pop", "random.orb", "random.bow", "random.bowhit", "game.player.hurt", "random.eat", "random.burp", "random.drink", "random.successful_hit", "mob.zombie.hurt", "dig.stone", "step.stone", "random.explode", "mob.endermen.portal", "random.click", "mob.slime.big", "mob.slime.small", "mob.chickenplop"] {
            let m = name_1122(n).unwrap_or_else(|| panic!("{n} 짝 없음"));
            assert!(id_of(m).is_some(), "{n} → {m} 번호 없음");
        }
        assert_eq!(category("entity.player.hurt"), 7);
        assert_eq!(category("entity.zombie.hurt"), 5);
        assert_eq!(category("block.stone.break"), 4);
        assert_eq!(category("entity.firework.launch"), 8, "1.12 aem 은 AMBIENT");
        assert_eq!(category("entity.firework_rocket.launch"), 8, "1.16 bgh 은 AMBIENT");
    }
}
