//! 아이템·효과 명령: effect(z CommandEffect), enchant(ab), give(aj, NBT), summon(bm, NBT), replaceitem(ax).

use crate::nbt::Tag;
use crate::proto::{Item, Out};
use crate::server::Server;

/// 정품 pe(Potion) 이름·표시 이름 (1.8.9)
pub const EFFECTS: &[(i32, &str, &str)] = &[
    (1, "speed", "Speed"),
    (2, "slowness", "Slowness"),
    (3, "haste", "Haste"),
    (4, "mining_fatigue", "Mining Fatigue"),
    (5, "strength", "Strength"),
    (6, "instant_health", "Instant Health"),
    (7, "instant_damage", "Instant Damage"),
    (8, "jump_boost", "Jump Boost"),
    (9, "nausea", "Nausea"),
    (10, "regeneration", "Regeneration"),
    (11, "resistance", "Resistance"),
    (12, "fire_resistance", "Fire Resistance"),
    (13, "water_breathing", "Water Breathing"),
    (14, "invisibility", "Invisibility"),
    (15, "blindness", "Blindness"),
    (16, "night_vision", "Night Vision"),
    (17, "hunger", "Hunger"),
    (18, "weakness", "Weakness"),
    (19, "poison", "Poison"),
    (20, "wither", "Wither"),
    (21, "health_boost", "Health Boost"),
    (22, "absorption", "Absorption"),
    (23, "saturation", "Saturation"),
];

/// ---- iscmd (audit712 #19) ---- 1.9~1.12 uz 등록에 생긴 효과 (1.12.2 uz.java:191~ — glowing·levitation·luck·unluck). 1.12 이상 서버만
pub const EFFECTS_112: &[(i32, &str, &str)] = &[(24, "glowing", "Glowing"), (25, "levitation", "Levitation"), (26, "luck", "Luck"), (27, "unluck", "Bad Luck")];

/// 이 서버 버전의 효과 표
pub fn effects() -> Vec<(i32, &'static str, &'static str)> {
    let mut v = EFFECTS.to_vec();
    if crate::ver::current() >= crate::ver::SrvVer::V1_12_2 {
        v.extend_from_slice(EFFECTS_112);
    }
    if crate::ver::current() >= crate::ver::SrvVer::V1_16_5 {
        v.extend_from_slice(EFFECTS_116);
    }
    v
}

/// ---- iscmd2 ---- 1.13~1.16 효과 (apw MobEffects 등록 28~32). 효과 목록·클라 표시까지만 — 느린 낙하·돌고래 헤엄·전달체·흉조 습격·마을 영웅 동작은 미확인(isrv 에 없음)
pub const EFFECTS_116: &[(i32, &str, &str)] = &[(28, "slow_falling", "Slow Falling"), (29, "conduit_power", "Conduit Power"), (30, "dolphins_grace", "Dolphin's Grace"), (31, "bad_omen", "Bad Omen"), (32, "hero_of_the_village", "Hero of the Village")];

/// 정품 aci(Enchantment) 이름 (1.8.9)
pub const ENCHANTS: &[(i16, &str, &str)] = &[
    (0, "protection", "Protection"),
    (1, "fire_protection", "Fire Protection"),
    (2, "feather_falling", "Feather Falling"),
    (3, "blast_protection", "Blast Protection"),
    (4, "projectile_protection", "Projectile Protection"),
    (5, "respiration", "Respiration"),
    (6, "aqua_affinity", "Aqua Affinity"),
    (7, "thorns", "Thorns"),
    (8, "depth_strider", "Depth Strider"),
    (16, "sharpness", "Sharpness"),
    (17, "smite", "Smite"),
    (18, "bane_of_arthropods", "Bane of Arthropods"),
    (19, "knockback", "Knockback"),
    (20, "fire_aspect", "Fire Aspect"),
    (21, "looting", "Looting"),
    (32, "efficiency", "Efficiency"),
    (33, "silk_touch", "Silk Touch"),
    (34, "unbreaking", "Unbreaking"),
    (35, "fortune", "Fortune"),
    (48, "power", "Power"),
    (49, "punch", "Punch"),
    (50, "flame", "Flame"),
    (51, "infinity", "Infinity"),
    (61, "luck_of_the_sea", "Luck of the Sea"),
    (62, "lure", "Lure"),
];

/// i.f(m, String) getItemByText: jy(이름공간 소문자) 로 minecraft: 표에서
fn item_row(v: &str) -> Option<&'static crate::block::ItemRow> {
    // Item.getByNameOrId: 숫자면 번호 (정품 1.8 i.f 그대로)
    if let Ok(n) = v.parse::<i32>() {
        return crate::block::item(n);
    }
    let r = crate::cmd_tr::res_loc(v);
    match r.strip_prefix("minecraft:") {
        Some(n) => crate::block::item_by_name(n),
        // ---- mods v5 2단계 ---- `모드id:이름` 블록 아이템
        None => crate::block::item_by_name(&r),
    }
}

pub fn command(srv: &mut Server, me: Option<usize>, src: (f64, f64, f64), a: &[&str]) -> Option<Vec<String>> {
    let Some(&cmd) = a.first() else { return None };
    let args = &a[1..];
    Some(match cmd {
        "effect" => effect(srv, me, src, args),
        "enchant" => enchant(srv, me, src, args),
        "give" => give(srv, me, src, args),
        "summon" => summon(srv, me, src, args),
        "replaceitem" => replaceitem(srv, me, src, args),
        "locate" => locate(srv, src, args),
        "advancement" => crate::v1122::advance::command(srv, me, src, args),
        "recipe" => crate::v1122::recipe::command(srv, me, src, args),
        "function" => crate::v1122::function::command(srv, me, src, args),
        "reload" => crate::v1122::function::reload_command(srv, args),
        // ---- isdpack ---- 1.13+ /datapack (임시 — iscmd 디스패처가 붙으면 그쪽으로)
        "datapack" => crate::datapack::command(srv, me, args),
        "stopsound" => crate::v1122::sound::stopsound(srv, me, src, args),
        "teleport" => crate::cmd::teleport(srv, me, src, args),
        _ => return None,
    })
}

/// pe.a() 번역 키 (pe 생성자의 c("potion.…"), 번호 1..23 순)
const POTION_KEYS: [&str; 23] = [
    "potion.moveSpeed", "potion.moveSlowdown", "potion.digSpeed", "potion.digSlowDown", "potion.damageBoost", "potion.heal", "potion.harm", "potion.jump",
    "potion.confusion", "potion.regeneration", "potion.resistance", "potion.fireResistance", "potion.waterBreathing", "potion.invisibility", "potion.blindness",
    "potion.nightVision", "potion.hunger", "potion.weakness", "potion.poison", "potion.wither", "potion.healthBoost", "potion.absorption", "potion.saturation",
];

pub fn potion_key(id: i32) -> String {
    // ---- iscmd2 ---- 1.9 부터 uz(Potion) 생성자 이름이 "effect.…" (1.12.2 uz.java: c("effect.harm") 꼴) · 24~27 glowing·levitation·luck·unluck
    if crate::ver::current() >= crate::ver::SrvVer::V1_12_2 {
        const MORE: [&str; 4] = ["effect.glowing", "effect.levitation", "effect.luck", "effect.unluck"];
        return match id {
            1..=23 => POTION_KEYS[(id - 1) as usize].replacen("potion.", "effect.", 1),
            24..=27 => MORE[(id - 24) as usize].to_string(),
            _ => String::new(),
        };
    }
    POTION_KEYS.get((id - 1) as usize).copied().unwrap_or("").to_string()
}

/// pe.b(String): jy 로 읽어 (이름공간 소문자·경로 그대로) minecraft:<이름> 표에서
fn potion_by_name(v: &str) -> Option<i32> {
    let r = crate::cmd_tr::res_loc(v);
    let path = r.strip_prefix("minecraft:")?;
    effects().iter().find(|e| e.1 == path).map(|e| e.0)
}

/// z CommandEffect.a(m, String[])
fn effect(srv: &mut Server, me: Option<usize>, src: (f64, f64, f64), a: &[&str]) -> Vec<String> {
    use crate::cmd_tr as tr;
    if a.len() < 2 {
        return vec![tr::usage("commands.effect.usage")];
    }
    // i.a(m, String, pr.class): 못 찾으면 UUID 로 읽어 보고 invalidUuid / entity.notFound
    let Ok(t) = crate::cmd_sel::one_entity(srv, me, src, a[0]) else {
        return vec![tr::entity_err(a[0])];
    };
    // pr.class 가 아니면 (수레·보트…) ca() = entity.notFound
    if matches!(t, crate::cmd_sel::Target::Other(_)) {
        return vec![tr::entity_not_found()];
    }
    let name = t.name(srv);
    if a[1] == "clear" {
        match t {
            crate::cmd_sel::Target::Player(i) => {
                if crate::potion::active(srv, i).is_empty() {
                    return vec![tr::err("commands.effect.failure.notActive.all", &[tr::s(&name)])];
                }
                crate::potion::clear(srv, i);
            }
            crate::cmd_sel::Target::Mob(i) => {
                if srv.mobs.list[i].effects.is_empty() {
                    return vec![tr::err("commands.effect.failure.notActive.all", &[tr::s(&name)])];
                }
                srv.mobs.list[i].effects.clear();
                srv.mobs.list[i].effects_dirty = true;
            }
            crate::cmd_sel::Target::Other(_) => {}
        }
        return vec![tr::ok("commands.effect.success.removed.all", &[tr::s(&name)])];
    }
    // a(☃[1], 1): 숫자(1 이상)가 아니면 pe.b(이름), 그것도 없으면 숫자 오류를 그대로
    let id = match tr::int_in(a[1], 1, i32::MAX) {
        Ok(n) => n,
        Err(e) => match potion_by_name(a[1]) {
            Some(id) => id,
            None => return vec![e],
        },
    };
    if !effects().iter().any(|e| e.0 == id) {
        return vec![tr::err("commands.effect.notFound", &[tr::s(id)])];
    }
    // pe.b() isInstant: 즉시 치유·피해
    let instant = matches!(id, 6 | 7);
    let mut dur = 600;
    let mut seconds = 30;
    if let Some(v) = a.get(2) {
        seconds = match tr::int_in(v, 0, 1000000) {
            Ok(n) => n,
            Err(e) => return vec![e],
        };
        dur = if instant { seconds } else { seconds * 20 };
    } else if instant {
        dur = 1;
    }
    let amp = match a.get(3) {
        Some(v) => match tr::int_in(v, 0, 255) {
            Ok(n) => n,
            Err(e) => return vec![e],
        },
        None => 0,
    };
    let particles = !a.get(4).is_some_and(|s| s.eq_ignore_ascii_case("true"));
    let key = &potion_key(id);
    if seconds > 0 {
        let e = crate::potion::Effect { id, amp, dur, ambient: false, particles };
        match t {
            crate::cmd_sel::Target::Player(i) => crate::potion::add(srv, i, e),
            crate::cmd_sel::Target::Mob(i) => crate::mob::effects::add(&mut srv.mobs.list[i], e),
            crate::cmd_sel::Target::Other(_) => {}
        }
        vec![tr::ok("commands.effect.success", &[tr::tr(key, &[]), tr::s(id), tr::s(amp), tr::s(&name), tr::s(seconds)])]
    } else {
        let has = match t {
            crate::cmd_sel::Target::Player(i) => crate::potion::active(srv, i).iter().any(|e| e.id == id),
            crate::cmd_sel::Target::Mob(i) => crate::mob::effects::has(&srv.mobs.list[i], id),
            crate::cmd_sel::Target::Other(_) => false,
        };
        if !has {
            return vec![tr::err("commands.effect.failure.notActive", &[tr::tr(key, &[]), tr::s(&name)])];
        }
        match t {
            crate::cmd_sel::Target::Player(i) => crate::potion::remove(srv, i, id),
            crate::cmd_sel::Target::Mob(i) => {
                crate::mob::effects::remove(&mut srv.mobs.list[i], id);
                srv.mobs.list[i].effects_dirty = true;
            }
            crate::cmd_sel::Target::Other(_) => {}
        }
        vec![tr::ok("commands.effect.success.removed", &[tr::tr(key, &[]), tr::s(&name)])]
    }
}

/// aci.d(int): 서버 en_US 로 번역한 이름 + " " + enchantment.level.N (1..10 은 로마 숫자, 그 밖은 키 그대로)
fn enchant_name_level(id: i16, lvl: i32) -> String {
    let name = ENCHANTS.iter().find(|e| e.0 == id).map(|e| e.2).unwrap_or("");
    const ROMAN: [&str; 10] = ["I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X"];
    let l = if (1..=10).contains(&lvl) { ROMAN[(lvl - 1) as usize].to_string() } else { format!("enchantment.level.{lvl}") };
    format!("{name} {l}")
}

/// aci.b(String): jy 로 읽어 minecraft:<이름>
fn enchant_by_name(v: &str) -> Option<i16> {
    let r = crate::cmd_tr::res_loc(v);
    let path = r.strip_prefix("minecraft:")?;
    ENCHANTS.iter().find(|e| e.1 == path).map(|e| e.0)
}

/// ab CommandEnchant.a(m, String[])
fn enchant(srv: &mut Server, me: Option<usize>, src: (f64, f64, f64), a: &[&str]) -> Vec<String> {
    use crate::cmd_tr as tr;
    if a.len() < 2 {
        return vec![tr::usage("commands.enchant.usage")];
    }
    let t = match crate::cmd_sel::one_player(srv, me, src, a[0]) {
        Ok(t) => t,
        Err(e) => return vec![e],
    };
    // 정품 ab.java: ☃.a(n.a.d, 0)
    crate::cmd::set_count(srv, 2, 0);
    // a(☃[1], 0): 숫자가 아니면 aci.b(이름), 없으면 숫자 오류
    let id = match tr::int_in(a[1], 0, i32::MAX) {
        Ok(n) => n,
        Err(e) => match enchant_by_name(a[1]) {
            Some(id) => id as i32,
            None => return vec![e],
        },
    };
    let h = srv.players[t].inv.held;
    let Some(mut it) = srv.players[t].inv.main[h].clone() else { return vec![tr::err("commands.enchant.noItem", &[])] };
    let Some(e) = i16::try_from(id).ok().and_then(crate::enchant::ench) else {
        return vec![tr::err("commands.enchant.notFound", &[tr::s(id)])];
    };
    let id = id as i16;
    // ---- iscmd ---- 정품 ab(1.8)·cd(1.12): aci.a(zx)/alk.a(aip) canApply = 모루 쪽 표 (보물·저주도 안 거른다 — cd.java:44).
    // 예전엔 인챈트 테이블 표(acj.a)를 봐서 칼에 날카로움 외 도끼 등 canApply 덮어쓰기가 빠졌다
    if !e.anvil.contains(&it.id) {
        return vec![tr::err("commands.enchant.cantEnchant", &[])];
    }
    let lvl = match a.get(2) {
        Some(v) => match tr::int_in(v, e.min_level, e.max_level) {
            Ok(n) => n,
            Err(er) => return vec![er],
        },
        None => 1,
    };
    // 이미 붙은 인챈트마다 other.a(this) canApplyTogether (aci.a 기본 = 같은 것이 아니면) — 같은 인챈트도 걸린다
    for (other, other_lvl) in crate::enchant::get_map(&it) {
        if crate::enchant::ench(other).is_none() {
            continue;
        }
        if other == id || !crate::enchant::compatible(other, id) {
            return vec![tr::err("commands.enchant.cantCombine", &[tr::s(enchant_name_level(id, lvl)), tr::s(enchant_name_level(other, other_lvl))])];
        }
    }
    crate::enchant::add(&mut it, id, lvl);
    srv.players[t].inv.main[h] = Some(it);
    srv.send_slot(t, 36 + h as i16);
    crate::cmd::set_count(srv, 2, 1);
    vec![tr::ok("commands.enchant.success", &[])]
}

fn give(srv: &mut Server, me: Option<usize>, src: (f64, f64, f64), a: &[&str]) -> Vec<String> {
    if a.len() < 2 {
        return vec![crate::cmd_tr::usage("commands.give.usage")];
    }
    let t = match crate::cmd_sel::one_player(srv, me, src, a[0]) {
        Ok(t) => t,
        Err(e) => return vec![e],
    };
    // i.f(m, String): jy 이름으로만 (zw.e.a(jy) — 1.8 은 숫자 id 를 받지 않는다)
    let Some(row) = item_row(a[1]) else { return vec![crate::cmd_tr::item_not_found(a[1])] };
    // 정품 a(astring[2], 1, 64)
    let count = match a.get(2) {
        Some(s) => match crate::cmd_tr::int_in(s, 1, 64) {
            Ok(n) => n,
            Err(e) => return vec![e],
        },
        None => 1,
    };
    // a(☃[3]) parseInt (범위 없음, zx 생성자가 short 로)
    let data = match a.get(3) {
        Some(s) => match crate::cmd_tr::int_in(s, i32::MIN, i32::MAX) {
            Ok(n) => n as i16,
            Err(e) => return vec![e],
        },
        None => 0,
    };
    let tag = if a.len() >= 5 {
        match crate::snbt::parse(&a[4..].join(" ")) {
            Ok(c) => Some(c),
            Err(e) => return vec![crate::cmd_tr::err("commands.give.tagError", &[crate::cmd_tr::s(e)])],
        }
    } else {
        None
    };
    // 정품 aj: zx 한 덩이를 wm.a(zx) 에 넣는다. 남은 몫(b)은 한 덩이로 바닥에 (아래)
    let mut left = count;
    let mut rest = 0;
    let mut rest_row: Option<Item> = None;
    while left > 0 {
        let n = left.min(row.stack.max(1));
        left -= n;
        let mut it = Item::new(row.id as i16, n as i8, data);
        it.tag = tag.clone();
        if let Some(r) = srv.players[t].inv.add(it) {
            rest += r.count as i32;
            rest_row = Some(r);
        }
    }
    let added = count - rest;
    // wm.a(zx) (wm.java:265-276): do { 앞=b; b=e(zx) } while (b>0 && b<앞) — 마지막 반복은 늘 b==0 이거나 진척 없음(b==앞).
    // 그래서 서바이벌은 다 들어가야만 true(일부만이면 false), 창작은 진척 없음이면 b=0 으로 true(남은 몫은 사라짐).
    let ok = rest == 0 || srv.players[t].creative();
    if ok {
        // aj: adm.a((pk)wn, "random.pop", 0.2F, ((r.nextFloat() - r.nextFloat()) * 0.7F + 1.0F) * 2.0F)
        // → lb.a(String,x,y,z,..) sendToAllNear(음량<=1 → 16칸) 받는 이는 대상 자신 포함 (정품 클라 RenderGlobal.playSound 는 비어 있음)
        let pitch = ((srv.randf() - srv.randf()) * 0.7 + 1.0) * 2.0;
        let (px, py, pz) = (srv.players[t].x, srv.players[t].y, srv.players[t].z);
        let mut o = Out::id(0x29);
        o.string("random.pop").i32((px * 8.0) as i32).i32((py * 8.0) as i32).i32((pz * 8.0) as i32).f32(0.2).u8(((pitch * 63.0) as i32).clamp(0, 255) as u8);
        for p in &srv.players {
            if p.joined && (p.x - px).powi(2) + (p.y - py).powi(2) + (p.z - pz).powi(2) < 16.0 * 16.0 {
                p.conn.send_raw(o.0.clone());
            }
        }
        // wn.bj.b() detectAndSendChanges
        srv.send_inventory(t);
        // b<=0: b=1 로 고쳐 떨구고 v() — 줍기 지연 32767 + age 5999 → 다음 틱에 사라진다
        let fake = Item::new(row.id as i16, 1, data);
        let eid = crate::entity::drop_from_player_delay(srv, t, fake, false, 32767);
        if let Some(e) = srv.entities.iter_mut().find(|e| e.eid == eid) {
            e.age = 5999;
        }
    } else {
        // 서바이벌에서 일부/전부 못 넣음: 소리·bj.b() 없이 남은 몫을 한 덩이로 떨구고 q() (줍기 지연 0). 주인 필드는 미이식
        if let Some(mut r) = rest_row {
            r.count = rest as i8;
            crate::entity::drop_from_player_delay(srv, t, r, false, 0);
        }
        srv.send_inventory(t);
    }
    // 정품 aj.java: 다 들어갔으면(창작 포함) 개수, 아니면 count - 남은 수
    crate::cmd::set_count(srv, 2, if ok { count } else { added });
    // aj: zx.C() — 넣은 뒤의 덩이 (다 들어갔으면 b = 1 로 고침, 아니면 남은 수), 태그 포함
    let mut shown = Item::new(row.id as i16, if ok { 1 } else { rest as i8 }, data);
    shown.tag = tag.clone();
    vec![crate::cmd_tr::ok("commands.give.success", &[crate::cmd_tr::item_display(&shown), crate::cmd_tr::s(count), crate::cmd_tr::s(&srv.players[t].name)])]
}

/// ---- isrv12 ---- 1.12.2 cr.a: 인수 하나, adm.a(이름, bn.c(), false) → hp("commands.locate.success", 이름, x, z).
/// 1.12 ayu ChunkGeneratorOverworld.a 의 "Stronghold" 만 — isrv 생성기의 요새 찾기(엔더의 눈과 같은 것, 1.8.9 요새 배치).
/// Monument·Village·Mansion·Mineshaft·Temple·Fortress·EndCity 는 미구현 → failure (정품은 찾음)
fn locate(srv: &mut Server, src: (f64, f64, f64), a: &[&str]) -> Vec<String> {
    if a.len() != 1 {
        return vec![crate::cmd_tr::usage("commands.locate.usage")];
    }
    let name = a[0];
    let (x, y, z) = (src.0.floor() as i32, src.1.floor() as i32, src.2.floor() as i32);
    // ---- wg1165 ---- 1.16.5 xk CommandLocate: 거리 = afm.d(sqrt(dx²+dz²)), 성공은 보낸 사람에게만 (sendSuccess false)
    if srv.props.ver == crate::ver::SrvVer::V1_16_5 {
        let key = name.to_ascii_lowercase();
        return match srv.world.gen.locate116(&key, x, z) {
            Some((lx, lz)) => {
                let (dx, dz) = ((lx - x) as f32, (lz - z) as f32);
                let dist = (dx * dx + dz * dz).sqrt().floor() as i32;
                let coords = serde_json::json!({
                    "translate": "chat.square_brackets",
                    "with": [crate::cmd_tr::tr("chat.coordinates", &[crate::cmd_tr::s(lx), crate::cmd_tr::s("~"), crate::cmd_tr::s(lz)])],
                    "color": "green",
                    "clickEvent": { "action": "suggest_command", "value": format!("/tp @s {lx} ~ {lz}") },
                    "hoverEvent": { "action": "show_text", "contents": crate::cmd_tr::tr("chat.coordinates.tooltip", &[]) },
                });
                vec![crate::cmd_tr::direct(crate::cmd_tr::tr("commands.locate.success", &[crate::cmd_tr::s(name), coords, crate::cmd_tr::s(dist)]))]
            }
            None => vec![crate::cmd_tr::err("commands.locate.failed", &[])],
        };
    }
    // ---- iscmd ---- 1.12.2 cr: amu.a(이름, bn.c(), false) — 그 세계 생성기가 이름을 안다 (겉세계 aym·네더 ayt·엔드 ayv).
    // Mansion·EndCity 는 isrv 생성기가 짓지 않아 늘 failure (정품은 찾는다 — 미구현)
    let found = match name {
        "Stronghold" if srv.world.dim == 0 => srv.world.gen.stronghold(x, y, z),
        "Village" | "Temple" | "Monument" | "Mineshaft" if srv.world.dim == 0 => srv.world.gen.locate12(name, x, z),
        "Fortress" if srv.world.dim == -1 => srv.world.gen.locate12(name, x, z),
        // ---- fix12s-struct ---- 겉세계 bcc Mansion · 엔드 bbh EndCity (aym·ayv 가 그 이름만 안다)
        "Mansion" if srv.world.dim == 0 => srv.world.gen.locate12_mut(name, x, z),
        "EndCity" if srv.world.dim == 1 => srv.world.gen.locate12_mut(name, x, z),
        _ => None,
    };
    match found {
        // cr: bn.a(new hp("commands.locate.success", 이름, x, z)) — notifyOperators 가 아니라 보낸 사람에게 직접
        Some((sx, _, sz)) => vec![crate::cmd_tr::direct(crate::cmd_tr::tr("commands.locate.success", &[crate::cmd_tr::s(name), crate::cmd_tr::s(sx), crate::cmd_tr::s(sz)]))],
        None => vec![crate::cmd_tr::err("commands.locate.failure", &[crate::cmd_tr::s(name)])],
    }
}

pub(crate) fn summon(srv: &mut Server, _me: Option<usize>, src: (f64, f64, f64), a: &[&str]) -> Vec<String> {
    if a.is_empty() {
        return vec![crate::cmd_tr::usage("commands.summon.usage")];
    }
    // ---- isrv12 ---- 1.12.2 등록 이름(vi, `minecraft:소문자`) → 1.8.9 저장 이름 + 갈라진 종류 (v1122/names.rs).
    // 모드 몹(`모드id:이름`)은 그대로 v5 로. 1.12 에 없는 이름·옛 이름은 summon.failed
    let v12 = srv.props.ver >= crate::ver::SrvVer::V1_12_2;
    let mut extra12 = None;
    // ---- iscmd2 ---- audit712 #36: 1.12 등록표(vi)에 있는데 isrv 1.8 저장 이름이 없는 것 — v1122 구름·송곳니 몸통으로 만든다
    let short12 = a[0].to_ascii_lowercase();
    let short12 = short12.strip_prefix("minecraft:").unwrap_or(&short12).to_string();
    let only12 = v12 && crate::v1122::names::MISSING.contains(&short12.as_str());
    let name: &str = if only12 {
        "isrv:only12"
    } else if v12 {
        match crate::v1122::names::entity(a[0]) {
            Some((old, extra)) => {
                extra12 = extra;
                old
            }
            None if a[0].contains(':') && !a[0].to_ascii_lowercase().starts_with("minecraft:") => a[0],
            // ---- mob1165 ---- 1.16.5 서버의 1.13~1.16 몹 (mob/m16.rs)
            None if crate::flat::on() && crate::mob::m16::by_name(&a[0].to_ascii_lowercase()).is_some() => crate::mob::m16::by_name(&a[0].to_ascii_lowercase()).map(|n| n.save_id()).unwrap_or(""),
            None => return vec![crate::cmd_tr::err("commands.summon.failed", &[])],
        }
    } else {
        a[0]
    };
    let (bx, by, bz) = src;
    let (x, y, z) = if a.len() >= 4 {
        // i.b(double, String, boolean): 범위 검사 없음, x·z 가운데 +0.5
        let x = match crate::cmd_tr::coord_b(bx, a[1], 0, 0, true) {
            Ok(v) => v,
            Err(e) => return vec![e],
        };
        let y = match crate::cmd_tr::coord_b(by, a[2], 0, 0, false) {
            Ok(v) => v,
            Err(e) => return vec![e],
        };
        let z = match crate::cmd_tr::coord_b(bz, a[3], 0, 0, true) {
            Ok(v) => v,
            Err(e) => return vec![e],
        };
        (x, y, z)
    } else {
        (bx, by, bz)
    };
    // 정품 bm 38-39: adm.e(cj) — y 가 0..256 이고 그 청크가 로드돼 있어야 한다
    if !(0.0..256.0).contains(&y) || !srv.world.is_loaded((x.floor() as i32) >> 4, (z.floor() as i32) >> 4) {
        return vec![crate::cmd_tr::err("commands.summon.outOfWorld", &[])];
    }
    // ---- iscmd2 ---- #36: ve EntityAreaEffectCloud · aej EntityEvokerFangs (1.12 vi 등록 3·33) 기본값으로 (NBT 칸은 미확인 — 안 읽음).
    // 화염구·셜커 탄·라마 침은 날아갈 목표·방향이 있어야 하는 몸통(v1122::proj)이라 아직 못 만든다 (미확인/다음)
    if only12 {
        match short12.as_str() {
            "area_effect_cloud" => srv.dims.here.clouds12.push(crate::v1122::cloud::Cloud::new(x, y, z)),
            // aej: 기다림 0 · 수명 22 · 주인 없음
            "evocation_fangs" => {
                crate::v1122::proj::fangs(srv, 0, x, y, z, 0.0, 0);
                if let Some(f) = srv.dims.here.proj12.last_mut() {
                    f.owner = None;
                }
            }
            "shulker_bullet" => crate::v1122::proj::summon_bullet(srv, x, y, z),
            "llama_spit" => crate::v1122::proj::summon_spit(srv, x, y, z),
            "dragon_fireball" => crate::fireball::summon_dragon(srv, x, y, z),
            _ => return vec![crate::cmd_tr::err("commands.summon.failed", &[])],
        }
        return vec![crate::cmd_tr::ok("commands.summon.success", &[])];
    }
    // bm 40-42: LightningBolt 는 NBT 를 읽기 전에 uv 를 만들어 세계에 넣는다
    if name == "LightningBolt" {
        crate::lightning::spawn(srv, x, y, z);
        return vec![crate::cmd_tr::ok("commands.summon.success", &[])];
    }
    // 광산 수레·보트 (pm 등록 이름 — 옛 "Minecart" 는 NBT 불러오기 전용이라 /summon 이 못 쓴다)
    let vehicle = name != "Minecart" && (crate::minecart::is_save_id(name) || crate::boat::is_save_id(name));
    // ---- mods v5 5단계 ---- 모드 몹 이름 (`모드id:이름`, NBT 칸은 아직 안 읽음)
    if let Some(r) = crate::v5::ent::summon_cmd(srv, name, x, y, z) {
        return r;
    }
    let kind = crate::mob::Kind::from_name(name);
    let hanging = crate::hanging::is_save_id(name);
    let stand = crate::armorstand::is_save_id(name);
    // ---- onecmd ---- uy FallingSand · uz Item (pm 등록 이름, NBT 로 만든다)
    let plain = crate::entity::is_save_id(name);
    // ---- eng3 ---- 경험치 구슬(pp)·화살(wq) — 정품 pm 등록 이름 XPOrb·Arrow (따로 된 저장소라 아래 사슬을 안 탄다)
    // ---- fix12s-mob ---- 1.12 분광 화살 (aeu) 도 화살 저장소로
    let orb_or_arrow = matches!(name, "XPOrb" | "Arrow") || name == "SpectralArrow" && crate::ver::current().v19();
    // ---- 버전 사슬 ---- 1.7.10 sg 에 없는 이름(ArmorStand·Endermite·Guardian·Rabbit) = 1.7 bu 의 sg.a(이름) null → 실패
    // ---- bug1165 ---- 던지는 것 4종·켜진 TNT (1.16.5 /summon snowball·egg·ender_pearl·experience_bottle·tnt 가 summon.failed 였다)
    use crate::bow::snowball::Throw;
    let throw = match name {
        "Snowball" => Some(Throw::Snowball),
        "ThrownEgg" => Some(Throw::Egg),
        "ThrownEnderpearl" => Some(Throw::Pearl),
        "ThrownExpBottle" => Some(Throw::XpBottle),
        _ => None,
    };
    let tnt = name == "PrimedTnt";
    if !srv.props.ver.has_entity_name(name) || (kind.is_none() && !vehicle && !hanging && !stand && !plain && !orb_or_arrow && throw.is_none() && !tnt) {
        return vec![crate::cmd_tr::err("commands.summon.failed", &[])];
    }
    // bm 44-57: dataTag → id 는 명령에 적은 이름으로 덮어쓴다
    let mut c = if a.len() >= 5 {
        match crate::snbt::parse(&a[4..].join(" ")) {
            Ok(c) => c,
            Err(e) => return vec![crate::cmd_tr::err("commands.summon.tagError", &[crate::cmd_tr::s(e)])],
        }
    } else {
        crate::nbt::Compound::new()
    };
    c.set("id", Tag::Str(name.into()));
    // ---- isrv12 ---- 1.11 에 갈라진 종류는 정품에선 클래스 자체 — 사용자 NBT 보다 앞선다 (ZombieType 등은 1.12 에 없는 칸)
    if let Some((k, v)) = extra12.clone() {
        c.set(k, v);
    }
    // bm 59-74: pk.b(d0,d1,d2, …) — NBT 의 Pos 가 아니라 명령 좌표에 놓는다
    c.set("Pos", Tag::doubles(&[x, y, z]));
    // ---- eng3 ---- pm.a(dn) → pp/wq + pk.f(dn). Riding 사슬은 이 둘엔 아직 안 붙인다 (구슬·화살이 타는 일 — 미확인·안 함)
    if throw.is_some() || tnt {
        let m = match c.get("Motion") {
            Some(Tag::List(_, l)) if l.len() == 3 => {
                let d = |i: usize| match &l[i] {
                    Tag::Double(v) => *v,
                    _ => 0.0,
                };
                (d(0), d(1), d(2))
            }
            _ => (0.0, 0.0, 0.0),
        };
        match throw {
            Some(k) => crate::bow::snowball::summon(srv, k, (x, y, z), m),
            // 1.8 uz·1.16 bcw: Fuse 칸 (1.8 byte · 1.9+ short) 없으면 0
            None => {
                let fuse = match c.get("Fuse") {
                    Some(Tag::Short(f)) => *f as i32,
                    Some(Tag::Byte(f)) => *f as i32,
                    Some(Tag::Int(f)) => *f,
                    _ => 0,
                };
                crate::tnt::summon(srv, x, y, z, fuse, m)
            }
        }
        return vec![crate::cmd_tr::ok("commands.summon.success", &[])];
    }
    if orb_or_arrow {
        let r = if name == "XPOrb" { crate::xp::load_tag(srv, &c) } else { crate::bow::summon_tag(srv, &c) };
        return match r {
            Some(_) => vec![crate::cmd_tr::ok("commands.summon.success", &[])],
            None => vec![crate::cmd_tr::err("commands.summon.failed", &[])],
        };
    }
    let base = if plain {
        // pm.a(dn) → uy(adm)/uz(adm) + pk.f(dn). Item 은 Item 칸이 비면 uz.a 가 J() → 정품도 summon.failed 가 아니라 성공으로 끝난다(미확인)
        crate::entity::load_tag(srv, &c)
    } else if stand {
        // um 은 ps 가 아니라 onInitialSpawn 이 없다 — NBT 만 읽는다
        crate::armorstand::load_tag(srv, &c)
    } else if hanging {
        // pm.a(dn) 뒤 pk.b(x,y,z,yaw,pitch) → un.b(x,y,z): 칸 = 명령 좌표의 칸 (그림 uq.b 는 옛 칸 + 차이 — 같은 칸이 된다고 봄, 미확인).
        // 붙을 면 검사는 하지 않는다 (101 틱 뒤 un.t_ 가 떨어뜨린다)
        c.set("TileX", Tag::Int(x.floor() as i32));
        c.set("TileY", Tag::Int(y.floor() as i32));
        c.set("TileZ", Tag::Int(z.floor() as i32));
        c.remove("Direction");
        c.remove("Dir");
        if !c.has("Facing") {
            c.set("Facing", Tag::Byte(0));
        }
        crate::hanging::load_tag(srv, &c)
    } else if vehicle {
        crate::vehicle::load_tag(srv, &c)
    } else if a.len() >= 5 {
        // NBT 가 있으면 pm.a(dn, adm) = readEntityFromNBT (onInitialSpawn 은 부르지 않는다 — flag)
        let seed = srv.mobs.rng().next_long();
        crate::mob::store::read(&c, seed).map(|m| crate::mob::add(srv, m))
    } else {
        // bm 70-72: !flag && pk instanceof ps → onInitialSpawn (mob::summon 이 그 자리)
        let eid = if crate::flat::on() { crate::mob::summon_cmd16(srv, kind.unwrap(), x, y, z) } else { crate::mob::summon(srv, kind.unwrap(), x, y, z) };
        if let Some((k, v)) = &extra12 {
            // ---- isrv12 ---- 1.12 의 따로 된 클래스 onInitialSpawn 을 1.8.9 몹 위에 덮는다
            crate::mob::retype_1122(srv, eid, k, v);
        }
        Some(eid)
    };
    let Some(base) = base else { return vec![crate::cmd_tr::err("commands.summon.failed", &[])] };
    // bm 77-86: Riding 사슬 — 각 자식을 같은 좌표에 만들고 앞 엔티티가 그 위에 탄다 (pk.a(pk) → S1B).
    // 자식은 몹뿐 아니라 수레·보트도 된다 (정품 pm.a 는 등록된 어느 엔티티든 만든다).
    let mut cur = Some(base);
    let mut child = c.compound("Riding").cloned();
    while let (Some(rider), Some(rc)) = (cur, child) {
        // pm.a(dn, adm) 는 이름을 대소문자 그대로 찾는다 (nameToClassMap)
        let mut id = rc.str("id").to_string();
        let mut cc = rc.clone();
        if v12 {
            // ---- isrv12 ---- 1.12 Riding/Passengers 의 id 도 1.12 이름
            if let Some((old, extra)) = crate::v1122::names::entity(&id) {
                id = old.to_string();
                cc.set("id", Tag::Str(id.clone()));
                if let Some((k, v)) = extra {
                    cc.set(k, v);
                }
            }
        }
        cc.set("Pos", Tag::doubles(&[x, y, z]));
        let eid = if crate::mob::Kind::from_save_id(&id).is_some() {
            let seed = srv.mobs.rng().next_long();
            crate::mob::store::read(&cc, seed).map(|m| crate::mob::add(srv, m))
        } else if crate::entity::is_save_id(&id) {
            crate::entity::load_tag(srv, &cc)
        } else if crate::armorstand::is_save_id(&id) {
            crate::armorstand::load_tag(srv, &cc)
        } else {
            crate::vehicle::load_tag(srv, &cc)
        };
        let Some(eid) = eid else { break };
        // 앞 엔티티(기수)가 자식(탈것)을 탄다 (pk.a(pk) — 떨어지는 블록·수레·거치대가 타는 것도 ride::mount).
        // 보트가 타는 것은 미확인(묶지 않는다)
        crate::ride::mount(srv, rider, eid);
        cur = Some(eid);
        child = rc.compound("Riding").cloned();
    }
    vec![crate::cmd_tr::ok("commands.summon.success", &[])]
}

fn slot_id(name: &str) -> Option<i32> {
    if let Some(n) = name.strip_prefix("slot.container.") {
        return n.parse::<i32>().ok();
    }
    if let Some(n) = name.strip_prefix("slot.hotbar.") {
        return n.parse::<i32>().ok();
    }
    if let Some(n) = name.strip_prefix("slot.inventory.") {
        return n.parse::<i32>().ok().map(|n| 9 + n);
    }
    if let Some(n) = name.strip_prefix("slot.enderchest.") {
        return n.parse::<i32>().ok().map(|n| 200 + n);
    }
    if let Some(n) = name.strip_prefix("slot.villager.") {
        return n.parse::<i32>().ok().map(|n| 300 + n);
    }
    if let Some(n) = name.strip_prefix("slot.horse.") {
        return n.parse::<i32>().ok().map(|n| 500 + n);
    }
    // ---- fix12s-mob ---- 1.12 db: slot.weapon·slot.weapon.mainhand 98, slot.weapon.offhand 99 (1.8 은 slot.weapon 99 하나)
    if crate::ver::current().v19() {
        match name {
            "slot.weapon" | "slot.weapon.mainhand" => return Some(98),
            "slot.weapon.offhand" => return Some(99),
            _ => {}
        }
    }
    Some(match name {
        "slot.weapon" => 99,
        "slot.armor.head" => 103,
        "slot.armor.chest" => 102,
        "slot.armor.legs" => 101,
        "slot.armor.feet" => 100,
        "slot.horse.saddle" => 400,
        "slot.horse.armor" => 401,
        "slot.horse.chest" => 499,
        _ => return None,
    })
}

/// ax: i.f(m, s) 로 아이템, 실패해도 afh.b(이름) 이 공기면 null (빈 칸)
fn parse_item(s: &str) -> Result<Option<Item>, String> {
    match item_row(s) {
        Some(row) => Ok(Some(Item::new(row.id as i16, 1, 0))),
        None => {
            let r = crate::cmd_tr::res_loc(s);
            if r == "minecraft:air" {
                Ok(None)
            } else {
                Err(crate::cmd_tr::item_not_found(s))
            }
        }
    }
}

/// ax CommandReplaceItem.a(m, String[])
fn replaceitem(srv: &mut Server, me: Option<usize>, src: (f64, f64, f64), a: &[&str]) -> Vec<String> {
    use crate::cmd_tr as tr;
    if a.is_empty() {
        return vec![tr::usage("commands.replaceitem.usage")];
    }
    let is_block = match a[0] {
        "entity" => false,
        "block" => true,
        _ => return vec![tr::usage("commands.replaceitem.usage")],
    };
    let mut i = if is_block {
        if a.len() < 6 {
            return vec![tr::usage("commands.replaceitem.block.usage")];
        }
        4
    } else {
        if a.len() < 4 {
            return vec![tr::usage("commands.replaceitem.entity.usage")];
        }
        2
    };
    // ax.e(String): 칸 이름 표, 없으면 commands.generic.parameter.invalid
    let Some(slot) = slot_id(a[i]) else { return vec![tr::err("commands.generic.parameter.invalid", &[tr::s(a[i])])] };
    // ---- fix12s-mob ---- 1.12 db.a: 메시지 첫 칸은 칸 이름 글자 그대로 (1.8 ax 는 번호) — 정품 대조에서 찾음
    let slot_shown = if crate::ver::current().v19() { tr::s(a[i]) } else { tr::s(slot) };
    i += 1;
    let mut item = match parse_item(a[i]) {
        Ok(v) => v,
        Err(e) => return vec![e],
    };
    i += 1;
    let count = match a.get(i) {
        Some(v) => {
            i += 1;
            match tr::int_in(v, 1, 64) {
                Ok(n) => n,
                Err(e) => return vec![e],
            }
        }
        None => 1,
    };
    let data = match a.get(i) {
        Some(v) => {
            i += 1;
            match tr::int_in(v, i32::MIN, i32::MAX) {
                Ok(n) => n as i16,
                Err(e) => return vec![e],
            }
        }
        None => 0,
    };
    let tag = if a.len() > i {
        match crate::snbt::parse(&a[i..].join(" ")) {
            Ok(c) => Some(c),
            Err(e) => return vec![tr::err("commands.replaceitem.tagError", &[tr::s(e)])],
        }
    } else {
        None
    };
    if let Some(it) = &mut item {
        it.count = count as i8;
        it.damage = data;
        it.tag = tag;
    }
    // ☃xxxxxx == null ? "Air" : zx.C()
    let shown = || item.as_ref().map(tr::item_display).unwrap_or_else(|| tr::s("Air"));
    let fail = |shown: serde_json::Value| vec![tr::err("commands.replaceitem.failed", &[slot_shown.clone(), tr::s(count), shown])];
    // 정품 ax.java: ☃.a(n.a.d, 0)
    crate::cmd::set_count(srv, 2, 0);
    if is_block {
        // a(m, String[], 1, false) parseBlockPos (기준 = 보낸 사람 블록 자리)
        let base = crate::cmd::block_base(src);
        let (x, y, z) = match tr::block_pos(base, a, 1, false) {
            Ok(p) => p,
            Err(e) => return vec![e],
        };
        let Some(kind) = crate::container::tiles::ensure(srv, (x, y, z)) else {
            return vec![tr::err("commands.replaceitem.noContainer", &[tr::s(x), tr::s(y), tr::s(z)])];
        };
        // og.o_() 범위 밖이면 조용히 지나간다 (성공 메시지는 그대로)
        if slot >= 0 && (slot as usize) < kind.size() {
            crate::container::tiles::set((x, y, z), slot as usize, item.clone());
            crate::container::tiles::flush(srv);
            crate::tile::send_update(srv, x, y, z);
        }
    } else {
        // i.b(m, String) getEntity
        let Ok(t) = crate::cmd_sel::one_entity(srv, me, src, a[1]) else {
            return vec![tr::entity_err(a[1])];
        };
        match t {
            crate::cmd_sel::Target::Player(pi) => {
                // wn.d(int, zx): 0..35 가방, 100..103 갑옷, 200.. 엔더 상자
                let v19 = crate::ver::current().v19();
                let ok = if v19 && slot == 98 {
                    // aed.c(int, aip): 98 주손(고른 칸) · 99 보조손
                    let h = srv.players[pi].inv.held;
                    srv.players[pi].inv.main[h] = item.clone();
                    true
                } else if v19 && slot == 99 {
                    srv.players[pi].inv.offhand = item.clone();
                    true
                } else if (0..36).contains(&slot) {
                    srv.players[pi].inv.main[slot as usize] = item.clone();
                    true
                } else if (100..104).contains(&slot) {
                    // wn.d: 100 발, 101 다리, 102 몸, 103 머리 → inv.armor[slot-100]
                    let armor = (slot - 100) as usize;
                    srv.players[pi].inv.armor[armor] = item.clone();
                    true
                } else {
                    false
                };
                if !ok {
                    return fail(shown());
                }
                srv.send_inventory(pi);
            }
            crate::cmd_sel::Target::Mob(mi) => {
                // ps.d(int, zx): 99 → 0, 그 밖 칸 − 100 + 1 (0..5). 아이템이 그 칸 것(ps.c)이 아니면 거짓 — 머리 칸의 블록(yo)만 예외
                // ---- fix12s-mob ---- 1.12 vq.c: 98 주손 · 99 보조손 · 100+ 갑옷, 손 칸은 갑옷이 아닌 것 아무거나 (vq.b 손끼리 같음)
                if crate::ver::current().v19() && (slot == 98 || slot == 99) {
                    if let Some(it) = &item {
                        if crate::mob::loot::slot_of(it) != 0 || it.id == 443 {
                            return fail(shown());
                        }
                    }
                    let m = &mut srv.mobs.list[mi];
                    if slot == 98 {
                        m.equipment[0] = item.clone();
                    } else {
                        m.offhand = item.clone();
                    }
                    m.meta_dirty = true;
                    crate::cmd::set_count(srv, 2, count);
                    return vec![tr::ok("commands.replaceitem.success", &[slot_shown.clone(), tr::s(count), shown()])];
                }
                let k = if slot == 99 { 0 } else { slot - 100 + 1 };
                if slot != 99 && !(0..5).contains(&k) {
                    return fail(shown());
                }
                if let Some(it) = &item {
                    if crate::mob::loot::slot_of(it) as i32 != k && !(k == 4 && it.id < 256) {
                        return fail(shown());
                    }
                }
                let slot = k;
                srv.mobs.list[mi].equipment[slot as usize] = item.clone();
                srv.mobs.list[mi].meta_dirty = true;
            }
            // ---- c1102 ---- pk.d(int, zx): 상자·호퍼 수레(vb.d)만 0..칸수 를 받고, 그 밖은 false
            crate::cmd_sel::Target::Other(e) => {
                if !crate::minecart::set_slot(e, slot, item.clone()) {
                    return fail(shown());
                }
            }
        }
    }
    crate::cmd::set_count(srv, 2, count);
    vec![tr::ok("commands.replaceitem.success", &[slot_shown.clone(), tr::s(count), shown()])]
}

#[cfg(test)]
mod tr_tests {
    use crate::proto::Item;

    /// zx.C(): [이름] + 희귀도 색 + show_item (id·Count·tag 다음 Damage — HashMap 버킷 순)
    #[test]
    fn item_display_follows_zx_c() {
        let v = crate::cmd_tr::item_display(&Item::new(1, 5, 0));
        assert_eq!(v["color"], "white");
        assert_eq!(v["extra"][0]["text"], "Stone");
        assert_eq!(v["hoverEvent"]["value"]["text"], "{id:\"minecraft:stone\",Count:5b,Damage:0s}");
        assert_eq!(crate::cmd_tr::item_display(&Item::new(322, 1, 1))["color"], "light_purple");
        assert_eq!(crate::cmd_tr::item_display(&Item::new(322, 1, 0))["color"], "aqua");
        let mut s = Item::new(276, 1, 0);
        crate::enchant::add(&mut s, 16, 1);
        let v = crate::cmd_tr::item_display(&s);
        assert_eq!(v["color"], "aqua", "인챈트 = rare");
        assert!(v["hoverEvent"]["value"]["text"].as_str().unwrap().starts_with("{id:\"minecraft:diamond_sword\",Count:1b,tag:{ench:"));
    }

    /// z: 즉시 효과는 초를 안 주면 1 틱, 이름은 jy 경로 대소문자 그대로, 숫자는 1 이상
    #[test]
    fn effect_keys_and_instant_default() {
        let mut srv = crate::server::test_server("efftr", 2);
        let z = crate::mob::summon(&mut srv, crate::mob::Kind::Zombie, 0.5, 4.0, 0.5);
        let sel = "@e[type=Zombie]";
        let out = crate::cmd::run_at_perm(&mut srv, None, None, &format!("effect {sel} instant_health"), (0.5, 4.0, 0.5));
        assert!(out[0].contains("commands.effect.success") && out[0].contains("potion.heal"), "{out:?}");
        let out = crate::cmd::run_at_perm(&mut srv, None, None, &format!("effect {sel} SPEED"), (0.5, 4.0, 0.5));
        assert!(out[0].contains("commands.generic.num.invalid"), "경로는 대소문자 그대로 {out:?}");
        let out = crate::cmd::run_at_perm(&mut srv, None, None, &format!("effect {sel} minecraft:speed 0"), (0.5, 4.0, 0.5));
        assert!(out[0].contains("commands.effect.failure.notActive"), "{out:?}");
        // i.a(m, String, Class): 이름도 선택자도 아니면 UUID 로 읽고, 모양이 틀리면 invalidUuid · 맞는데 없으면 notFound
        let out = crate::cmd::run_at_perm(&mut srv, None, None, "effect nobody speed", (0.5, 4.0, 0.5));
        assert!(out[0].contains("commands.generic.entity.invalidUuid"), "{out:?}");
        let out = crate::cmd::run_at_perm(&mut srv, None, None, "effect 0-0-0-0-0 speed", (0.5, 4.0, 0.5));
        assert!(out[0].contains("commands.generic.entity.notFound"), "{out:?}");
        // 선택자가 아무것도 못 고르면 j.a 는 본체를 안 부른다 (메시지 없음)
        let out = crate::cmd::run_at_perm(&mut srv, None, None, "effect @e[type=Cow] speed", (0.5, 4.0, 0.5));
        assert!(out.is_empty(), "{out:?}");
        let _ = z;
    }
    /// ---- eng3 ---- /summon XPOrb·Arrow (정품 bm → pm.a(dn): pp·wq 도 등록 이름) — NBT 칸(Value·Age·damage·Motion·Fire)
    #[test]
    fn eng3_summon_orb_and_arrow() {
        let mut srv = crate::server::test_server("eng3-summon", 2);
        let (o0, a0) = (crate::xp::orb_count(), crate::bow::count());
        let out = crate::cmd::run_at_perm(&mut srv, None, None, "summon XPOrb ~ ~1 ~ {Value:7s}", (0.5, 4.0, 0.5));
        assert!(out[0].contains("commands.summon.success"), "{out:?}");
        assert_eq!((crate::xp::orb_count(), crate::xp::orb_total()), (o0 + 1, 7), "구슬 하나 값 7");
        let (_, p, v, _) = crate::xp::orbs_brief().into_iter().last().unwrap();
        assert_eq!((p, v), ((0.5, 5.0, 0.5), (0.0, 0.0, 0.0)), "~ 는 그 자리 (i.b: 상대 좌표엔 +0.5 없음), Motion 없으면 0");
        let out = crate::cmd::run_at_perm(&mut srv, None, None, "summon Arrow 0 10 0 {damage:5.0d,Fire:40s,Motion:[0.0d,-0.5d,0.0d]}", (0.5, 4.0, 0.5));
        assert!(out[0].contains("commands.summon.success"), "{out:?}");
        assert_eq!(crate::bow::count(), a0 + 1);
        let (e, p, v, _) = crate::bow::arrows_brief().into_iter().last().unwrap();
        assert_eq!((p, v), ((0.5, 10.0, 0.5), (0.0, -0.5, 0.0)));
        assert_eq!(crate::bow::fire_of(e), Some(40), "불 틱도 NBT 그대로");
        // 기본 (NBT 없음) 도 된다
        let out = crate::cmd::run_at_perm(&mut srv, None, None, "summon Arrow", (0.5, 4.0, 0.5));
        assert!(out[0].contains("commands.summon.success"), "{out:?}");
    }
}
