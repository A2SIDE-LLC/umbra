//! ---- iscmd2 ---- 1.16.5 세계·놀이 명령: wy experience(+xp) · ww enchant · yg spawnpoint · yh setworldspawn · xr playsound · yl stopsound ·
//! xq particle · wk bossbar · xa forceload · yb schedule · wg attribute · xk locate · xj locatebiome · xu recipe · wf advancement ·
//! yj spreadplayers · yx worldborder · wm clone · xw replaceitem · xl loot.
//! 나무는 정품 S11 과 같은 노드. 몸통은 옛 몸통(1.12 문법)을 속 명령으로 부르거나 isrv 자료를 바로 바꾸고, 1.16 전용 패킷(소리·입자·보스 막대)은
//! 서버 속 S3F raw16 으로 1.16 패킷 통째를 보낸다. 몸통이 isrv 에 없는 것은 줄마다 「미확인」을 적었다.

use super::args::{ArgT, Coords, ParticleOpt, Val};
use super::cmds::{coords, ents, has_lit, item_comp, legacy, one, who};
use super::reader::{s, CmdErr};
use super::tree::{Ctx, Out, Tree};
use super::{name_comp, ok, tr};
use crate::cmd_sel::Target;
use crate::server::Server;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

type R = Result<i32, CmdErr>;

const F: f32 = f32::MAX;
const I: i32 = i32::MAX;

pub fn register(t: &mut Tree) {
    experience(t);
    // ww enchant
    let k = t.lit(0, "enchant");
    t.perm(k, 2);
    let tg = t.arg(k, "targets", ArgT::Entity(false, false));
    let e = t.arg(tg, "enchantment", ArgT::Enchant);
    t.exec(e, enchant);
    let l = t.arg(e, "level", ArgT::Int(0, I));
    t.exec(l, enchant);
    // yg spawnpoint
    let k = t.lit(0, "spawnpoint");
    t.perm(k, 2);
    t.exec(k, spawnpoint);
    let tg = t.arg(k, "targets", ArgT::Entity(false, true));
    t.exec(tg, spawnpoint);
    let p = t.arg(tg, "pos", ArgT::BlockPos);
    t.exec(p, spawnpoint);
    let a = t.arg(p, "angle", ArgT::Angle);
    t.exec(a, spawnpoint);
    // yh setworldspawn
    let k = t.lit(0, "setworldspawn");
    t.perm(k, 2);
    t.exec(k, setworldspawn);
    let p = t.arg(k, "pos", ArgT::BlockPos);
    t.exec(p, setworldspawn);
    let a = t.arg(p, "angle", ArgT::Angle);
    t.exec(a, setworldspawn);
    sounds(t);
    particle_tree(t);
    bossbar_tree(t);
    forceload_tree(t);
    schedule_tree(t);
    attribute_tree(t);
    // xk locate
    let k = t.lit(0, "locate");
    t.perm(k, 2);
    for (l, _, _) in STRUCTS {
        let n = t.lit(k, l);
        t.exec(n, locate);
    }
    // xj locatebiome
    let k = t.lit(0, "locatebiome");
    t.perm(k, 2);
    let b = t.arg(k, "biome", ArgT::Res);
    t.suggest(b, "minecraft:available_biomes");
    t.exec(b, locatebiome);
    // xu recipe
    let k = t.lit(0, "recipe");
    t.perm(k, 2);
    for l in ["give", "take"] {
        let n = t.lit(k, l);
        let tg = t.arg(n, "targets", ArgT::Entity(false, true));
        let all = t.lit(tg, "*");
        t.exec(all, recipe);
        let r = t.arg(tg, "recipe", ArgT::Res);
        t.suggest(r, "minecraft:all_recipes");
        t.exec(r, recipe);
    }
    advancement_tree(t);
    // yj spreadplayers
    let k = t.lit(0, "spreadplayers");
    t.perm(k, 2);
    let c = t.arg(k, "center", ArgT::Vec2);
    let d = t.arg(c, "spreadDistance", ArgT::Float(0.0, F));
    let m = t.arg(d, "maxRange", ArgT::Float(1.0, F));
    let rt = t.arg(m, "respectTeams", ArgT::Bool);
    let tg = t.arg(rt, "targets", ArgT::Entity(false, false));
    t.exec(tg, spreadplayers);
    let u = t.lit(m, "under");
    let h = t.arg(u, "maxHeight", ArgT::Int(0, I));
    let rt = t.arg(h, "respectTeams", ArgT::Bool);
    let tg = t.arg(rt, "targets", ArgT::Entity(false, false));
    t.exec(tg, spreadplayers);
    worldborder_tree(t);
    clone_tree(t);
    // xw replaceitem
    let k = t.lit(0, "replaceitem");
    t.perm(k, 2);
    let b = t.lit(k, "block");
    let p = t.arg(b, "pos", ArgT::BlockPos);
    let sl = t.arg(p, "slot", ArgT::ItemSlot);
    let it = t.arg(sl, "item", ArgT::Item);
    t.exec(it, replaceitem);
    let c = t.arg(it, "count", ArgT::Int(1, 64));
    t.exec(c, replaceitem);
    let e = t.lit(k, "entity");
    let tg = t.arg(e, "targets", ArgT::Entity(false, false));
    let sl = t.arg(tg, "slot", ArgT::ItemSlot);
    let it = t.arg(sl, "item", ArgT::Item);
    t.exec(it, replaceitem);
    let c = t.arg(it, "count", ArgT::Int(1, 64));
    t.exec(c, replaceitem);
    loot_tree(t);
}

// ───────── 도움 ─────────

fn players(srv: &Server, ctx: &Ctx, name: &str) -> Result<Vec<usize>, CmdErr> {
    Ok(ents(srv, ctx, name, true, true)?.into_iter().filter_map(|t| if let Target::Player(i) = t { Some(i) } else { None }).collect())
}

/// `<key>.single` [앞…, 이름] / `<key>.multiple` [앞…, 수]
fn sm(srv: &Server, key: &str, pre: &[Value], list: &[Target]) -> Value {
    let mut a = pre.to_vec();
    if list.len() == 1 {
        a.push(name_comp(srv, list[0]));
        tr(&format!("{key}.single"), &a)
    } else {
        a.push(s(list.len()));
        tr(&format!("{key}.multiple"), &a)
    }
}

fn pl(v: &[usize]) -> Vec<Target> {
    v.iter().map(|&i| Target::Player(i)).collect()
}

/// 서버 속 S3F raw16 — 1.16 패킷 통째 (1.16.5 서버에서만 부른다)
fn send16(srv: &Server, i: usize, body: &[u8]) {
    let mut o = crate::proto::Out::id(0x3F);
    o.string(crate::flat::RAW16_CHANNEL).bytes(body);
    srv.players[i].conn.send(o);
}

/// 옛 몸통 출력에서 `prefix` 로 시작하는 번역 줄의 인자
fn legacy_with(out: &[String], prefix: &str) -> Option<Vec<Value>> {
    for l in out {
        let Some(k) = l.find('{') else { continue };
        let Ok(v) = serde_json::from_str::<Value>(&l[k..]) else { continue };
        if v["translate"].as_str().is_some_and(|t| t.starts_with(prefix)) {
            return Some(v["with"].as_array().cloned().unwrap_or_default());
        }
    }
    None
}

fn dim_id(srv: &Server) -> &'static str {
    match srv.world.dim {
        -1 => "minecraft:the_nether",
        1 => "minecraft:the_end",
        _ => "minecraft:overworld",
    }
}

fn jf(v: f32) -> Value {
    s(crate::cmd::jfloat(v))
}

fn jd(v: f64) -> Value {
    s(crate::cmd::jnum(v))
}

/// 1.16 아이템 이름 → 서버 (id, meta)
fn item_of(name: &str) -> Option<(i32, i32)> {
    super::data::table()
        .items
        .iter()
        .find(|(n, ..)| *n == name)
        .map(|&(_, id, meta)| (id as i32, meta as i32))
        // ---- bug1165 ---- 1.16.5 모드의 새 아이템 (확장 번호 3800..)
        .or_else(|| crate::flat::on().then(|| crate::flat::item_named(name).map(|x| (x.id as i32, 0))).flatten())
}

/// 서버 (id, meta) → 1.16 아이템 이름
fn item_name(id: i16, meta: i16) -> String {
    super::data::table()
        .items
        .iter()
        .find(|&&(_, i, m)| i as i16 == id && m as i16 == meta)
        .or_else(|| super::data::table().items.iter().find(|&&(_, i, _)| i as i16 == id))
        .map(|(n, ..)| n.to_string())
        // ---- bug1165 ---- 확장 아이템 (1.16.5 모드) 은 등록 이름 그대로
        .or_else(|| crate::flat::item(id as i32).map(|x| x.name.clone()))
        .unwrap_or_else(|| "minecraft:air".into())
}

/// SlotArgument 번호 → 1.12 `slot.…` 이름 (옛 replaceitem)
fn slot12(n: i32) -> String {
    match n {
        0..=53 => format!("slot.container.{n}"),
        98 => "slot.weapon.mainhand".into(),
        99 => "slot.weapon.offhand".into(),
        100 => "slot.armor.feet".into(),
        101 => "slot.armor.legs".into(),
        102 => "slot.armor.chest".into(),
        103 => "slot.armor.head".into(),
        200..=226 => format!("slot.enderchest.{}", n - 200),
        300..=307 => format!("slot.villager.{}", n - 300),
        400 => "slot.horse.saddle".into(),
        401 => "slot.horse.armor".into(),
        499 => "slot.horse.chest".into(),
        _ => format!("slot.horse.{}", n - 500),
    }
}

// ───────── wy experience ─────────

fn experience(t: &mut Tree) {
    let k = t.lit(0, "experience");
    t.perm(k, 2);
    for (l, lo) in [("add", i32::MIN), ("set", 0)] {
        let n = t.lit(k, l);
        let tg = t.arg(n, "targets", ArgT::Entity(false, true));
        let a = t.arg(tg, "amount", ArgT::Int(lo, I));
        t.exec(a, xp);
        for u in ["levels", "points"] {
            let x = t.lit(a, u);
            t.exec(x, xp);
        }
    }
    let n = t.lit(k, "query");
    let tg = t.arg(n, "targets", ArgT::Entity(true, true));
    for u in ["levels", "points"] {
        let x = t.lit(tg, u);
        t.exec(x, xp);
    }
    let x = t.lit(0, "xp");
    t.perm(x, 2);
    t.redirect(x, k, None, false);
}

/// bfw.d(int) giveExperiencePoints (음수도 — 1.16)
fn give_points(srv: &mut Server, i: usize, amount: i32) {
    if amount >= 0 {
        crate::xp::add_xp(srv, i, amount);
        return;
    }
    let cap = |srv: &Server, i: usize| crate::xp::bar_cap(srv.players[i].xp_level) as f32;
    {
        let c = cap(srv, i);
        let p = &mut srv.players[i];
        p.xp_bar += amount as f32 / c;
        p.xp_total = (p.xp_total as i64 + amount as i64).clamp(0, i32::MAX as i64) as i32;
    }
    while srv.players[i].xp_bar < 0.0 {
        let f = srv.players[i].xp_bar * cap(srv, i);
        if srv.players[i].xp_level > 0 {
            crate::xp::add_levels(srv, i, -1);
            srv.players[i].xp_bar = 1.0 + f / cap(srv, i);
        } else {
            crate::xp::add_levels(srv, i, -1);
            srv.players[i].xp_bar = 0.0;
        }
    }
    srv.send_xp(i);
}

fn xp(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let levels = has_lit(ctx, "levels");
    let unit = if levels { "levels" } else { "points" };
    if has_lit(ctx, "query") {
        let i = players(srv, ctx, "targets")?[0];
        let v = if levels { srv.players[i].xp_level } else { (srv.players[i].xp_bar * crate::xp::bar_cap(srv.players[i].xp_level) as f32).floor() as i32 };
        ok(out, &ctx.src, tr(&format!("commands.experience.query.{unit}"), &[name_comp(srv, Target::Player(i)), s(v)]), false);
        return Ok(v);
    }
    let list = players(srv, ctx, "targets")?;
    let amount = ctx.get("amount").int();
    if has_lit(ctx, "add") {
        for &i in &list {
            if levels {
                crate::xp::add_levels(srv, i, amount);
                srv.send_xp(i);
            } else {
                give_points(srv, i, amount);
            }
        }
        ok(out, &ctx.src, sm(srv, &format!("commands.experience.add.{unit}.success"), &[s(amount)], &pl(&list)), true);
        return Ok(list.len() as i32);
    }
    let mut n = 0;
    for &i in &list {
        if levels {
            srv.players[i].xp_level = amount;
        } else {
            // aah.a(int) setExperiencePoints: 다음 레벨에 드는 양 이상이면 안 됨
            let need = crate::xp::bar_cap(srv.players[i].xp_level) as f32;
            if amount as f32 >= need {
                continue;
            }
            srv.players[i].xp_bar = (amount as f32 / need).clamp(0.0, (need - 1.0) / need);
        }
        srv.send_xp(i);
        n += 1;
    }
    if n == 0 {
        return Err(CmdErr::new("commands.experience.set.points.invalid", &[]));
    }
    ok(out, &ctx.src, sm(srv, &format!("commands.experience.set.{unit}.success"), &[s(amount)], &pl(&list)), true);
    Ok(list.len() as i32)
}

// ───────── ww enchant ─────────

/// 1.16 Enchantment.getMaxLevel (bpp…)
fn ench_max(id: &str) -> i32 {
    match id.trim_start_matches("minecraft:") {
        "protection" | "fire_protection" | "feather_falling" | "blast_protection" | "projectile_protection" | "piercing" => 4,
        "sharpness" | "smite" | "bane_of_arthropods" | "efficiency" | "power" | "impaling" => 5,
        "respiration" | "thorns" | "depth_strider" | "soul_speed" | "looting" | "sweeping" | "unbreaking" | "fortune" | "luck_of_the_sea" | "lure" | "loyalty" | "riptide" | "quick_charge" => 3,
        "frost_walker" | "knockback" | "fire_aspect" | "punch" => 2,
        _ => 1,
    }
}

fn enchant(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let list = ents(srv, ctx, "targets", true, false)?;
    let id = ctx.get("enchantment").str().to_string();
    let level = if ctx.has("level") { ctx.get("level").int() } else { 1 };
    let max = ench_max(&id);
    if level > max {
        return Err(CmdErr::new("commands.enchant.failed.level", &[s(level), s(max)]));
    }
    let single = list.len() == 1;
    let mut n = 0;
    for &t in &list {
        let Target::Player(i) = t else {
            // 몹 손 아이템 — 옛 몸통은 플레이어만 (미확인: 1.16 몹 손에 든 아이템)
            if single {
                return Err(CmdErr::new(if super::cmds::living(srv, t) { "commands.enchant.failed.itemless" } else { "commands.enchant.failed.entity" }, &[s(&get_name_str(srv, t))]));
            }
            continue;
        };
        let held = srv.players[i].inv.held_item().cloned();
        let Some(it) = held else {
            if single {
                return Err(CmdErr::new("commands.enchant.failed.itemless", &[s(&get_name_str(srv, t))]));
            }
            continue;
        };
        if legacy(srv, &ctx.src, &format!("enchant {} {id} {level}", who(srv, t))).0 {
            n += 1;
        } else if single {
            // getName(stack).getString() — 영어 이름은 클라 언어 몫 (미확인: 서버는 1.16 아이템 id)
            return Err(CmdErr::new("commands.enchant.failed.incompatible", &[s(item_name(it.id, it.damage))]));
        }
    }
    if n == 0 {
        return Err(CmdErr::new("commands.enchant.failed", &[]));
    }
    // Enchantment.getFullname: 저주는 빨강·나머지 회색, (레벨≠1 또는 최대≠1) 이면 " " + enchantment.level.N
    let curse = id.ends_with("_curse");
    let mut extra = vec![];
    if level != 1 || max != 1 {
        extra.push(json!(" "));
        extra.push(json!({"translate": format!("enchantment.level.{level}")}));
    }
    let mut c = json!({"translate": format!("enchantment.{}", id.replacen(':', ".", 1)), "color": if curse { "red" } else { "gray" }});
    if !extra.is_empty() {
        c["extra"] = Value::Array(extra);
    }
    ok(out, &ctx.src, sm(srv, "commands.enchant.success", &[c], &list), true);
    Ok(n)
}

// ───────── yg spawnpoint · yh setworldspawn ─────────

fn angle_of(ctx: &Ctx) -> f32 {
    match ctx.get("angle") {
        Val::Angle(rel, v) => (if *rel { ctx.src.rot.1 + v } else { *v }).pipe_wrap(),
        _ => 0.0,
    }
}

trait Wrap {
    fn pipe_wrap(self) -> f32;
}
impl Wrap for f32 {
    /// afm.g wrapDegrees (−180..180)
    fn pipe_wrap(self) -> f32 {
        let mut f = self % 360.0;
        if f >= 180.0 {
            f -= 360.0;
        }
        if f < -180.0 {
            f += 360.0;
        }
        f
    }
}

fn block_pos(ctx: &Ctx, name: &str) -> (i32, i32, i32) {
    if ctx.has(name) {
        coords(ctx, name).block(&ctx.src)
    } else {
        let p = ctx.src.pos;
        (p.0.floor() as i32, p.1.floor() as i32, p.2.floor() as i32)
    }
}

fn spawnpoint(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let list = if ctx.has("targets") {
        players(srv, ctx, "targets")?
    } else {
        match ctx.src.ent {
            Some(Target::Player(i)) => vec![i],
            _ => return Err(CmdErr::new("permissions.requires.player", &[])),
        }
    };
    let (x, y, z) = block_pos(ctx, "pos");
    let ang = angle_of(ctx);
    for &i in &list {
        // aah.a(차원, 자리, 각도, 강제 참, 알림 거짓) — isrv 는 차원·각도를 따로 두지 않는다 (미확인)
        srv.players[i].spawn_point = Some((x, y, z));
        srv.players[i].spawn_forced = true;
    }
    ok(out, &ctx.src, sm(srv, "commands.spawnpoint.success", &[s(x), s(y), s(z), jf(ang), s(dim_id(srv))], &pl(&list)), true);
    Ok(list.len() as i32)
}

fn setworldspawn(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let (x, y, z) = block_pos(ctx, "pos");
    let ang = angle_of(ctx);
    legacy(srv, &ctx.src, &format!("setworldspawn {x} {y} {z}"));
    // ServerLevel.setDefaultSpawnPos(자리, 각도) — 각도는 level.dat SpawnAngle (1.16 패킷 0x42 의 각도는 와이어 몫, 미확인)
    srv.level.data.set("SpawnAngle", crate::nbt::Tag::Float(ang));
    ok(out, &ctx.src, tr("commands.setworldspawn.success", &[s(x), s(y), s(z), jf(ang)]), true);
    Ok(1)
}

// ───────── xr playsound · yl stopsound ─────────

/// adg SoundSource 차례 = 1.16 번호
const SOURCES: [&str; 10] = ["master", "music", "record", "weather", "block", "hostile", "neutral", "player", "ambient", "voice"];

fn sounds(t: &mut Tree) {
    let k = t.lit(0, "playsound");
    t.perm(k, 2);
    let snd = t.arg(k, "sound", ArgT::Res);
    t.suggest(snd, "minecraft:available_sounds");
    for src in SOURCES {
        let l = t.lit(snd, src);
        let tg = t.arg(l, "targets", ArgT::Entity(false, true));
        t.exec(tg, playsound);
        let p = t.arg(tg, "pos", ArgT::Vec3);
        t.exec(p, playsound);
        let v = t.arg(p, "volume", ArgT::Float(0.0, F));
        t.exec(v, playsound);
        let pi = t.arg(v, "pitch", ArgT::Float(0.0, 2.0));
        t.exec(pi, playsound);
        let m = t.arg(pi, "minVolume", ArgT::Float(0.0, 1.0));
        t.exec(m, playsound);
    }
    let k = t.lit(0, "stopsound");
    t.perm(k, 2);
    let tg = t.arg(k, "targets", ArgT::Entity(false, true));
    t.exec(tg, stopsound);
    for src in std::iter::once("*").chain(SOURCES) {
        let l = t.lit(tg, src);
        // 정품 yl: literal("*") 은 실행 없이 then(sound) 만 — 소리 칸마다는 executes
        if src != "*" {
            t.exec(l, stopsound);
        }
        let snd = t.arg(l, "sound", ArgT::Res);
        t.suggest(snd, "minecraft:available_sounds");
        t.exec(snd, stopsound);
    }
}

fn float_or(ctx: &Ctx, name: &str, d: f32) -> f32 {
    match ctx.get(name) {
        Val::Float(v) => *v,
        Val::Double(v) => *v as f32,
        _ => d,
    }
}

fn source_of(ctx: &Ctx) -> Option<usize> {
    SOURCES.iter().position(|l| has_lit(ctx, l))
}

fn playsound(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let list = players(srv, ctx, "targets")?;
    let sound = ctx.get("sound").str().to_string();
    let src = source_of(ctx).unwrap_or(0);
    let pos = if ctx.has("pos") { coords(ctx, "pos").pos(&ctx.src) } else { ctx.src.pos };
    let vol = float_or(ctx, "volume", 1.0);
    let pitch = float_or(ctx, "pitch", 1.0);
    let minv = float_or(ctx, "minVolume", 0.0);
    let range = (if vol > 1.0 { (vol * 16.0) as f64 } else { 16.0 }).powi(2);
    let mut n = 0;
    for &i in &list {
        let p = &srv.players[i];
        let (dx, dy, dz) = (pos.0 - p.x, pos.1 - p.y, pos.2 - p.z);
        let d2 = dx * dx + dy * dy + dz * dz;
        let (mut at, mut v) = (pos, vol);
        if d2 > range {
            if minv <= 0.0 {
                continue;
            }
            let d = d2.sqrt();
            at = (p.x + dx / d * 2.0, p.y + dy / d * 2.0, p.z + dz / d * 2.0);
            v = minv;
        }
        // pk ClientboundCustomSoundPacket (1.16 0x18): 이름 · 출처 · 좌표×8 · 크기 · 높낮이
        let mut o = crate::proto::Out::id(0x18);
        o.string(&sound).varint(src as i32).i32((at.0 * 8.0) as i32).i32((at.1 * 8.0) as i32).i32((at.2 * 8.0) as i32).f32(v).f32(pitch);
        send16(srv, i, &o.0);
        n += 1;
    }
    if n == 0 {
        return Err(CmdErr::new("commands.playsound.failed", &[]));
    }
    ok(out, &ctx.src, sm(srv, "commands.playsound.success", &[s(&sound)], &pl(&list)), true);
    Ok(n)
}

fn stopsound(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let list = players(srv, ctx, "targets")?;
    let src = source_of(ctx);
    let sound = ctx.has("sound").then(|| ctx.get("sound").str().to_string());
    for &i in &list {
        // ri ClientboundStopSoundPacket (1.16 0x52): 깃발(1 출처 · 2 소리)
        let mut o = crate::proto::Out::id(0x52);
        let f = src.is_some() as u8 | ((sound.is_some() as u8) << 1);
        o.u8(f);
        if let Some(sc) = src {
            o.varint(sc as i32);
        }
        if let Some(sn) = &sound {
            o.string(sn);
        }
        send16(srv, i, &o.0);
    }
    let c = match (src, &sound) {
        (Some(sc), Some(sn)) => tr("commands.stopsound.success.source.sound", &[s(sn), s(SOURCES[sc])]),
        (Some(sc), None) => tr("commands.stopsound.success.source.any", &[s(SOURCES[sc])]),
        (None, Some(sn)) => tr("commands.stopsound.success.sourceless.sound", &[s(sn)]),
        (None, None) => tr("commands.stopsound.success.sourceless.any", &[]),
    };
    ok(out, &ctx.src, c, true);
    Ok(list.len() as i32)
}

// ───────── xq particle ─────────

fn particle_tree(t: &mut Tree) {
    let k = t.lit(0, "particle");
    t.perm(k, 2);
    let n = t.arg(k, "name", ArgT::Particle);
    t.exec(n, particle);
    let p = t.arg(n, "pos", ArgT::Vec3);
    t.exec(p, particle);
    let d = t.arg(p, "delta", ArgT::Vec3);
    let sp = t.arg(d, "speed", ArgT::Float(0.0, F));
    let c = t.arg(sp, "count", ArgT::Int(0, I));
    t.exec(c, particle);
    for l in ["force", "normal"] {
        let m = t.lit(c, l);
        t.exec(m, particle);
        let v = t.arg(m, "viewers", ArgT::Entity(false, true));
        t.exec(v, particle);
    }
}

fn particle(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let Val::Particle(id, opt) = ctx.get("name").clone() else { return Ok(0) };
    let short = id.trim_start_matches("minecraft:");
    let pid = super::args::PARTICLES.iter().position(|p| *p == short).unwrap_or(0) as i32;
    let pos = if ctx.has("pos") { coords(ctx, "pos").pos(&ctx.src) } else { ctx.src.pos };
    let d = if ctx.has("delta") {
        match coords(ctx, "delta") {
            // Vec3Argument 는 절대 값만 쓰는 게 아니라 출처 기준 — 정품 그대로 getPosition (미확인: ~ 델타)
            Coords::World(w) => (w[0].1, w[1].1, w[2].1),
            Coords::Local(l) => (l[0], l[1], l[2]),
        }
    } else {
        (0.0, 0.0, 0.0)
    };
    let speed = float_or(ctx, "speed", 0.0);
    let count = if ctx.has("count") { ctx.get("count").int() } else { 0 };
    let force = has_lit(ctx, "force");
    let viewers: Vec<usize> = if ctx.has("viewers") { players(srv, ctx, "viewers")? } else { (0..srv.players.len()).filter(|&i| srv.players[i].joined).collect() };
    // ra ClientboundLevelParticlesPacket (1.16 0x22)
    let mut o = crate::proto::Out::id(0x22);
    o.i32(pid).bool(force).f64(pos.0).f64(pos.1).f64(pos.2).f32(d.0 as f32).f32(d.1 as f32).f32(d.2 as f32).f32(speed).i32(count);
    match opt {
        ParticleOpt::Dust(r, g, b, sc) => {
            o.f32(r).f32(g).f32(b).f32(sc);
        }
        ParticleOpt::Block(st) => {
            o.varint(st as i32);
        }
        ParticleOpt::Item(name) => {
            let i16 = item_of(&name).and_then(|(id, m)| crate::v1165::tables::item16(id as i16, m as i16));
            match i16 {
                Some(v) => {
                    o.bool(true).varint(v).i8(1).u8(0);
                }
                None => {
                    o.bool(false);
                }
            }
        }
        ParticleOpt::None => {}
    }
    // ServerLevel.sendParticles(플레이어, …, force): 같은 세계 · force 면 512, 아니면 32 칸 안
    let lim = if force { 512.0f64 } else { 32.0 };
    let mut n = 0;
    for i in viewers {
        let p = &srv.players[i];
        let d2 = (p.x - pos.0).powi(2) + (p.y - pos.1).powi(2) + (p.z - pos.2).powi(2);
        if d2 < lim * lim {
            send16(srv, i, &o.0);
            n += 1;
        }
    }
    if n == 0 {
        return Err(CmdErr::new("commands.particle.failed", &[]));
    }
    ok(out, &ctx.src, tr("commands.particle.success", &[s(&id)]), true);
    Ok(n)
}

// ───────── wk bossbar ─────────

#[derive(Clone)]
struct Bar {
    name: Value,
    color: usize,
    style: usize,
    value: i32,
    max: i32,
    visible: bool,
    /// wc.i 플레이어 UUID
    players: BTreeSet<u128>,
    uuid: u128,
}

thread_local! {
    /// wd CustomBossEvents (세계 저장 CustomBossEvents 는 미확인 — 다시 켜면 사라짐)
    static BARS: RefCell<BTreeMap<String, Bar>> = RefCell::new(BTreeMap::new());
    /// xa ForcedChunksSavedData (차원 → 청크들) — 붙잡아 두기 효과는 미확인
    static FORCED: RefCell<BTreeMap<i32, BTreeSet<(i32, i32)>>> = RefCell::new(BTreeMap::new());
    /// yb TimerQueue (발동 틱, 차례, 이름) — 이름이 `#` 로 시작하면 태그
    static TIMERS: RefCell<Vec<(i64, u64, String)>> = const { RefCell::new(Vec::new()) };
    static TIMER_SEQ: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// wg 속성 바꾼 값: (엔티티 UUID, 속성) → (밑값, [(UUID, 이름, 값, 연산)])
    static ATTRS: RefCell<BTreeMap<(u128, String), (Option<f64>, Vec<(u128, String, f64, usize)>)>> = RefCell::new(BTreeMap::new());
}

const COLORS: [&str; 7] = ["pink", "blue", "red", "green", "yellow", "purple", "white"];
/// aok.a 의 ChatFormatting
const COLOR_FMT: [&str; 7] = ["light_purple", "blue", "dark_red", "green", "yellow", "dark_blue", "white"];
const STYLES: [&str; 5] = ["progress", "notched_6", "notched_10", "notched_12", "notched_20"];

impl Bar {
    fn pct(&self) -> f32 {
        (self.value as f32 / self.max as f32).clamp(0.0, 1.0)
    }
    /// wc.e(): [이름] + 색 + 호버 id + 끼워넣기 id
    fn comp(&self, id: &str) -> Value {
        json!({"translate": "chat.square_brackets", "with": [self.name], "color": COLOR_FMT[self.color],
            "hoverEvent": {"action": "show_text", "contents": {"text": id}}, "insertion": id})
    }
    /// pu ClientboundBossEventPacket (1.16 0x0C): 0 더하기 · 1 빼기 · 2 진행 · 3 이름 · 4 모양 · 5 깃발
    fn packet(&self, action: i32) -> Vec<u8> {
        let mut o = crate::proto::Out::id(0x0C);
        o.uuid(self.uuid).varint(action);
        match action {
            0 => {
                o.string(&self.name.to_string()).f32(self.pct()).varint(self.color as i32).varint(self.style as i32).u8(0);
            }
            2 => {
                o.f32(self.pct());
            }
            3 => {
                o.string(&self.name.to_string());
            }
            4 => {
                o.varint(self.color as i32).varint(self.style as i32);
            }
            _ => {}
        }
        o.0
    }
    fn online(&self, srv: &Server) -> Vec<usize> {
        (0..srv.players.len()).filter(|&i| srv.players[i].joined && self.players.contains(&srv.players[i].uuid)).collect()
    }
    /// aad.a(pu.a): 보일 때만 모두에게
    fn broadcast(&self, srv: &Server, action: i32) {
        if self.visible {
            let p = self.packet(action);
            for i in self.online(srv) {
                send16(srv, i, &p);
            }
        }
    }
}

fn bossbar_tree(t: &mut Tree) {
    let k = t.lit(0, "bossbar");
    t.perm(k, 2);
    let a = t.lit(k, "add");
    let id = t.arg(a, "id", ArgT::Res);
    let n = t.arg(id, "name", ArgT::Component);
    t.exec(n, bossbar);
    let r = t.lit(k, "remove");
    let id = t.arg(r, "id", ArgT::Res);
    t.suggest(id, "minecraft:ask_server");
    t.exec(id, bossbar);
    let l = t.lit(k, "list");
    t.exec(l, bossbar);
    let st = t.lit(k, "set");
    let id = t.arg(st, "id", ArgT::Res);
    t.suggest(id, "minecraft:ask_server");
    let n = t.lit(id, "name");
    let c = t.arg(n, "name", ArgT::Component);
    t.exec(c, bossbar);
    let col = t.lit(id, "color");
    for c in COLORS {
        let x = t.lit(col, c);
        t.exec(x, bossbar);
    }
    let sty = t.lit(id, "style");
    for c in STYLES {
        let x = t.lit(sty, c);
        t.exec(x, bossbar);
    }
    let v = t.lit(id, "value");
    let x = t.arg(v, "value", ArgT::Int(0, I));
    t.exec(x, bossbar);
    let m = t.lit(id, "max");
    let x = t.arg(m, "max", ArgT::Int(1, I));
    t.exec(x, bossbar);
    let v = t.lit(id, "visible");
    let x = t.arg(v, "visible", ArgT::Bool);
    t.exec(x, bossbar);
    let p = t.lit(id, "players");
    t.exec(p, bossbar);
    let x = t.arg(p, "targets", ArgT::Entity(false, true));
    t.exec(x, bossbar);
    let g = t.lit(k, "get");
    let id = t.arg(g, "id", ArgT::Res);
    t.suggest(id, "minecraft:ask_server");
    for l in ["value", "max", "visible", "players"] {
        let x = t.lit(id, l);
        t.exec(x, bossbar);
    }
}

/// ns.b(모음, 성분): ", " 회색으로 잇기
fn gray_join(mut items: Vec<Value>) -> Value {
    // 정품 ns.b: 하나뿐이면 그 성분의 복사(e()) 를 그대로 (정품 1.16.5 서버 /bossbar list 대조)
    if items.len() == 1 {
        return items.pop().unwrap();
    }
    if items.is_empty() {
        return json!({"text": ""});
    }
    let mut extra = Vec::new();
    for (k, v) in items.into_iter().enumerate() {
        if k > 0 {
            extra.push(json!({"text": ", ", "color": "gray"}));
        }
        extra.push(v);
    }
    json!({"text": "", "extra": extra})
}

fn bossbar(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let id = ctx.get("id").str().to_string();
    if has_lit(ctx, "list") {
        let comps: Vec<Value> = BARS.with(|b| b.borrow().iter().map(|(k, v)| v.comp(k)).collect());
        if comps.is_empty() {
            ok(out, &ctx.src, tr("commands.bossbar.list.bars.none", &[]), false);
        } else {
            let n = comps.len();
            ok(out, &ctx.src, tr("commands.bossbar.list.bars.some", &[s(n), gray_join(comps)]), false);
        }
        return Ok(BARS.with(|b| b.borrow().len()) as i32);
    }
    if has_lit(ctx, "add") {
        if BARS.with(|b| b.borrow().contains_key(&id)) {
            return Err(CmdErr::new("commands.bossbar.create.failed", &[s(&id)]));
        }
        let name = resolve(srv, ctx, "name")?;
        // wc(id, 이름): 흰색 · progress · 값 0 · 최대 100 · 보임
        let bar = Bar { name, color: 6, style: 0, value: 0, max: 100, visible: true, players: BTreeSet::new(), uuid: rand_uuid(srv) };
        let c = bar.comp(&id);
        BARS.with(|b| b.borrow_mut().insert(id.clone(), bar));
        ok(out, &ctx.src, tr("commands.bossbar.create.success", &[c]), true);
        return Ok(BARS.with(|b| b.borrow().len()) as i32);
    }
    let Some(mut bar) = BARS.with(|b| b.borrow().get(&id).cloned()) else { return Err(CmdErr::new("commands.bossbar.unknown", &[s(&id)])) };
    let c = bar.comp(&id);
    let r: R = if has_lit(ctx, "remove") {
        // wd.a(wc) 전에 b() removeAllPlayers
        for i in bar.online(srv) {
            if bar.visible {
                send16(srv, i, &bar.packet(1));
            }
        }
        BARS.with(|b| b.borrow_mut().remove(&id));
        ok(out, &ctx.src, tr("commands.bossbar.remove.success", &[c]), true);
        return Ok(BARS.with(|b| b.borrow().len()) as i32);
    } else if has_lit(ctx, "get") {
        if has_lit(ctx, "value") {
            ok(out, &ctx.src, tr("commands.bossbar.get.value", &[c, s(bar.value)]), true);
            Ok(bar.value)
        } else if has_lit(ctx, "max") {
            ok(out, &ctx.src, tr("commands.bossbar.get.max", &[c, s(bar.max)]), true);
            Ok(bar.max)
        } else if has_lit(ctx, "visible") {
            let key = if bar.visible { "commands.bossbar.get.visible.visible" } else { "commands.bossbar.get.visible.hidden" };
            ok(out, &ctx.src, tr(key, &[c]), true);
            Ok(bar.visible as i32)
        } else {
            let on = bar.online(srv);
            if on.is_empty() {
                ok(out, &ctx.src, tr("commands.bossbar.get.players.none", &[c]), true);
            } else {
                let names = gray_join(on.iter().map(|&i| name_comp(srv, Target::Player(i))).collect());
                ok(out, &ctx.src, tr("commands.bossbar.get.players.some", &[c, s(on.len()), names]), true);
            }
            Ok(on.len() as i32)
        }
    } else if has_lit(ctx, "name") {
        let name = resolve(srv, ctx, "name")?;
        if name == bar.name {
            return Err(CmdErr::new("commands.bossbar.set.name.unchanged", &[]));
        }
        bar.name = name;
        bar.broadcast(srv, 3);
        ok(out, &ctx.src, tr("commands.bossbar.set.name.success", &[bar.comp(&id)]), true);
        Ok(0)
    } else if let Some(col) = COLORS.iter().position(|l| has_lit(ctx, l)).filter(|_| has_lit(ctx, "color")) {
        if bar.color == col {
            return Err(CmdErr::new("commands.bossbar.set.color.unchanged", &[]));
        }
        bar.color = col;
        bar.broadcast(srv, 4);
        ok(out, &ctx.src, tr("commands.bossbar.set.color.success", &[bar.comp(&id)]), true);
        Ok(0)
    } else if let Some(sty) = STYLES.iter().position(|l| has_lit(ctx, l)) {
        if bar.style == sty {
            return Err(CmdErr::new("commands.bossbar.set.style.unchanged", &[]));
        }
        bar.style = sty;
        bar.broadcast(srv, 4);
        ok(out, &ctx.src, tr("commands.bossbar.set.style.success", &[c]), true);
        Ok(0)
    } else if has_lit(ctx, "value") {
        let v = ctx.get("value").int();
        if bar.value == v {
            return Err(CmdErr::new("commands.bossbar.set.value.unchanged", &[]));
        }
        let old = bar.pct();
        bar.value = v;
        if bar.pct() != old {
            bar.broadcast(srv, 2);
        }
        ok(out, &ctx.src, tr("commands.bossbar.set.value.success", &[c, s(v)]), true);
        Ok(v)
    } else if has_lit(ctx, "max") {
        let v = ctx.get("max").int();
        if bar.max == v {
            return Err(CmdErr::new("commands.bossbar.set.max.unchanged", &[]));
        }
        let old = bar.pct();
        bar.max = v;
        if bar.pct() != old {
            bar.broadcast(srv, 2);
        }
        ok(out, &ctx.src, tr("commands.bossbar.set.max.success", &[c, s(v)]), true);
        Ok(v)
    } else if has_lit(ctx, "visible") {
        let v = matches!(ctx.get("visible"), Val::Bool(true));
        if bar.visible == v {
            return Err(CmdErr::new(if v { "commands.bossbar.set.visibility.unchanged.visible" } else { "commands.bossbar.set.visibility.unchanged.hidden" }, &[]));
        }
        bar.visible = v;
        let p = bar.packet(if v { 0 } else { 1 });
        for i in bar.online(srv) {
            send16(srv, i, &p);
        }
        ok(out, &ctx.src, tr(if v { "commands.bossbar.set.visible.success.visible" } else { "commands.bossbar.set.visible.success.hidden" }, &[c]), true);
        Ok(0)
    } else {
        // players [targets]: wc.a(Collection) — 빠진 사람 빼고 새 사람 넣기
        let now: Vec<usize> = if ctx.has("targets") { players(srv, ctx, "targets")? } else { vec![] };
        let want: BTreeSet<u128> = now.iter().map(|&i| srv.players[i].uuid).collect();
        if want == bar.players {
            return Err(CmdErr::new("commands.bossbar.set.players.unchanged", &[]));
        }
        for i in bar.online(srv) {
            if !want.contains(&srv.players[i].uuid) && bar.visible {
                send16(srv, i, &bar.packet(1));
            }
        }
        for &i in &now {
            if !bar.players.contains(&srv.players[i].uuid) && bar.visible {
                send16(srv, i, &bar.packet(0));
            }
        }
        bar.players = want;
        if now.is_empty() {
            ok(out, &ctx.src, tr("commands.bossbar.set.players.success.none", &[c]), true);
        } else {
            let names = gray_join(now.iter().map(|&i| name_comp(srv, Target::Player(i))).collect());
            ok(out, &ctx.src, tr("commands.bossbar.set.players.success.some", &[c, s(now.len()), names]), true);
        }
        Ok(now.len() as i32)
    };
    BARS.with(|b| b.borrow_mut().insert(id, bar));
    r
}

/// ---- execute store … bossbar <id> value|max (wx: wc.a(int) / wc.b(int) — 없는 막대면 그냥 지나감)
pub fn store_boss(srv: &mut Server, id: &str, max: bool, v: i32) {
    let Some(mut bar) = BARS.with(|b| b.borrow().get(id).cloned()) else { return };
    let old = bar.pct();
    if max {
        bar.max = v;
    } else {
        bar.value = v;
    }
    if bar.pct() != old {
        bar.broadcast(srv, 2);
    }
    BARS.with(|b| b.borrow_mut().insert(id.to_string(), bar));
}

/// 성분 인수 풀기 (ns.a(출처, 성분, null, 0))
fn resolve(srv: &Server, ctx: &Ctx, name: &str) -> Result<Value, CmdErr> {
    let v = match ctx.get(name) {
        Val::Json(v) => v.clone(),
        _ => json!(""),
    };
    crate::cmd_run::process_component(srv, ctx.src.me, ctx.src.pos, &v, None).map_err(|_| CmdErr::new("argument.entity.notfound.entity", &[]))
}

fn rand_uuid(srv: &mut Server) -> u128 {
    let a = srv.rand() as u64;
    let b = srv.rand() as u64;
    let hi = (a & !0xF000) | 0x4000;
    let lo = (b & 0x3FFF_FFFF_FFFF_FFFF) | 0x8000_0000_0000_0000;
    ((hi as u128) << 64) | lo as u128
}

// ───────── xa forceload ─────────

fn forceload_tree(t: &mut Tree) {
    let k = t.lit(0, "forceload");
    t.perm(k, 2);
    let a = t.lit(k, "add");
    let f = t.arg(a, "from", ArgT::ColumnPos);
    t.exec(f, forceload);
    let to = t.arg(f, "to", ArgT::ColumnPos);
    t.exec(to, forceload);
    let r = t.lit(k, "remove");
    let f = t.arg(r, "from", ArgT::ColumnPos);
    t.exec(f, forceload);
    let to = t.arg(f, "to", ArgT::ColumnPos);
    t.exec(to, forceload);
    let all = t.lit(r, "all");
    t.exec(all, forceload);
    let q = t.lit(k, "query");
    t.exec(q, forceload);
    let p = t.arg(q, "pos", ArgT::ColumnPos);
    t.exec(p, forceload);
}

fn col(ctx: &Ctx, name: &str) -> (i32, i32) {
    let (x, _, z) = coords(ctx, name).block(&ctx.src);
    (x, z)
}

fn cp(c: (i32, i32)) -> String {
    format!("[{}, {}]", c.0, c.1)
}

fn forceload(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let dim = srv.world.dim;
    let did = dim_id(srv);
    if has_lit(ctx, "query") {
        if ctx.has("pos") {
            let (x, z) = col(ctx, "pos");
            let c = (x >> 4, z >> 4);
            if FORCED.with(|f| f.borrow().get(&dim).is_some_and(|s| s.contains(&c))) {
                ok(out, &ctx.src, tr("commands.forceload.query.success", &[s(cp(c)), s(did)]), false);
                return Ok(1);
            }
            return Err(CmdErr::new("commands.forceload.query.failure", &[s(cp(c)), s(did)]));
        }
        let list: Vec<(i32, i32)> = FORCED.with(|f| f.borrow().get(&dim).map(|s| s.iter().copied().collect()).unwrap_or_default());
        // ChunkPos 정렬은 toLong 순서 (미확인: 정품 sorted() 은 Long 비교 — z 높은 32 비트, x 낮은 32 비트)
        let mut sorted = list.clone();
        sorted.sort_by_key(|&(x, z)| ((z as i64) << 32) | (x as i64 & 0xFFFF_FFFF));
        let joined = sorted.iter().map(|&c| cp(c)).collect::<Vec<_>>().join(", ");
        match list.len() {
            0 => ok(out, &ctx.src, tr("commands.forceload.added.none", &[s(did)]), false),
            1 => ok(out, &ctx.src, tr("commands.forceload.list.single", &[s(did), s(joined)]), false),
            n => ok(out, &ctx.src, tr("commands.forceload.list.multiple", &[s(n), s(did), s(joined)]), false),
        }
        return Ok(list.len() as i32);
    }
    if has_lit(ctx, "all") {
        FORCED.with(|f| f.borrow_mut().remove(&dim));
        ok(out, &ctx.src, tr("commands.forceload.removed.all", &[s(did)]), true);
        return Ok(0);
    }
    let add = has_lit(ctx, "add");
    let a = col(ctx, "from");
    let b = if ctx.has("to") { col(ctx, "to") } else { a };
    let (x0, z0, x1, z1) = (a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1));
    if x0 < -30000000 || z0 < -30000000 || x1 >= 30000000 || z1 >= 30000000 {
        return Err(CmdErr::new("argument.pos.outofworld", &[]));
    }
    let (cx0, cz0, cx1, cz1) = (x0 >> 4, z0 >> 4, x1 >> 4, z1 >> 4);
    let n = (cx1 - cx0 + 1) as i64 * (cz1 - cz0 + 1) as i64;
    if n > 256 {
        return Err(CmdErr::new("commands.forceload.toobig", &[s(256), s(n)]));
    }
    let mut changed = 0;
    let mut first = None;
    FORCED.with(|f| {
        let mut f = f.borrow_mut();
        let set = f.entry(dim).or_default();
        for x in cx0..=cx1 {
            for z in cz0..=cz1 {
                let ch = if add { set.insert((x, z)) } else { set.remove(&(x, z)) };
                if ch {
                    changed += 1;
                    first.get_or_insert((x, z));
                }
            }
        }
    });
    if changed == 0 {
        return Err(CmdErr::new(if add { "commands.forceload.added.failure" } else { "commands.forceload.removed.failure" }, &[]));
    }
    let w = if add { "added" } else { "removed" };
    if changed == 1 {
        ok(out, &ctx.src, tr(&format!("commands.forceload.{w}.single"), &[s(cp(first.unwrap())), s(did)]), true);
    } else {
        ok(out, &ctx.src, tr(&format!("commands.forceload.{w}.multiple"), &[s(changed), s(did), s(cp((cx0, cz0))), s(cp((cx1, cz1)))]), true);
    }
    Ok(changed)
}

// ───────── yb schedule ─────────

fn schedule_tree(t: &mut Tree) {
    let k = t.lit(0, "schedule");
    t.perm(k, 2);
    let f = t.lit(k, "function");
    let fa = t.arg(f, "function", ArgT::Function);
    t.suggest(fa, "minecraft:ask_server");
    let tm = t.arg(fa, "time", ArgT::Time);
    t.exec(tm, schedule);
    for l in ["append", "replace"] {
        let x = t.lit(tm, l);
        t.exec(x, schedule);
    }
    let c = t.lit(k, "clear");
    let g = t.arg(c, "function", ArgT::Greedy);
    t.suggest(g, "minecraft:ask_server");
    t.exec(g, schedule);
}

fn schedule(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    if has_lit(ctx, "clear") {
        let name = ctx.get("function").str().to_string();
        let n = TIMERS.with(|t| {
            let mut t = t.borrow_mut();
            let before = t.len();
            t.retain(|(_, _, k)| *k != name);
            before - t.len()
        });
        if n == 0 {
            return Err(CmdErr::new("commands.schedule.cleared.failure", &[s(&name)]));
        }
        ok(out, &ctx.src, tr("commands.schedule.cleared.success", &[s(n), s(&name)]), true);
        return Ok(n as i32);
    }
    let Val::Func(tag, id) = ctx.get("function").clone() else { return Ok(0) };
    // ev.a: 없는 함수·태그는 실행 때 오류
    if tag {
        if crate::v1122::function::tag(srv, &id).is_none() {
            return Err(CmdErr::new("arguments.function.tag.unknown", &[s(&id)]));
        }
    } else if !srv.func12.map.contains_key(&id) {
        return Err(CmdErr::new("arguments.function.unknown", &[s(&id)]));
    }
    let dt = ctx.get("time").int();
    if dt == 0 {
        return Err(CmdErr::new("commands.schedule.same_tick", &[]));
    }
    let at = srv.level.time() + dt as i64;
    let key = if tag { format!("#{id}") } else { id.clone() };
    let append = has_lit(ctx, "append");
    TIMERS.with(|t| {
        let mut t = t.borrow_mut();
        if !append {
            t.retain(|(_, _, k)| *k != key);
        }
        let seq = TIMER_SEQ.with(|c| {
            let v = c.get();
            c.set(v + 1);
            v
        });
        t.push((at, seq, key.clone()));
    });
    let k = if tag { "commands.schedule.created.tag" } else { "commands.schedule.created.function" };
    ok(out, &ctx.src, tr(k, &[s(&id), s(dt), s(at)]), true);
    Ok(at.rem_euclid(i32::MAX as i64) as i32)
}

/// TimerQueue.tick(서버, 게임 시각): 때가 된 것을 차례로 (FunctionCallback · FunctionTagCallback — 서버 출처 권한 2·조용히)
pub fn schedule_tick(srv: &mut Server) {
    let now = srv.level.time();
    let due: Vec<String> = TIMERS.with(|t| {
        let mut t = t.borrow_mut();
        t.sort_by_key(|&(at, seq, _)| (at, seq));
        let k = t.iter().take_while(|(at, ..)| *at <= now).count();
        t.drain(..k).map(|(_, _, n)| n).collect()
    });
    for name in due {
        let _ = crate::datapack::run_function(srv, &name);
    }
}

// ───────── wg attribute ─────────

fn attribute_tree(t: &mut Tree) {
    let k = t.lit(0, "attribute");
    t.perm(k, 2);
    let tg = t.arg(k, "target", ArgT::Entity(true, false));
    let at = t.arg(tg, "attribute", ArgT::Res);
    t.suggest(at, "minecraft:ask_server");
    let g = t.lit(at, "get");
    t.exec(g, attribute);
    let sc = t.arg(g, "scale", ArgT::Double(f64::MIN, f64::MAX));
    t.exec(sc, attribute);
    let b = t.lit(at, "base");
    let bg = t.lit(b, "get");
    t.exec(bg, attribute);
    let sc = t.arg(bg, "scale", ArgT::Double(f64::MIN, f64::MAX));
    t.exec(sc, attribute);
    let bs = t.lit(b, "set");
    let v = t.arg(bs, "value", ArgT::Double(f64::MIN, f64::MAX));
    t.exec(v, attribute);
    let m = t.lit(at, "modifier");
    let a = t.lit(m, "add");
    let u = t.arg(a, "uuid", ArgT::Uuid);
    let n = t.arg(u, "name", ArgT::Str);
    let v = t.arg(n, "value", ArgT::Double(f64::MIN, f64::MAX));
    for l in ["add", "multiply", "multiply_base"] {
        let x = t.lit(v, l);
        t.exec(x, attribute);
    }
    let r = t.lit(m, "remove");
    let u = t.arg(r, "uuid", ArgT::Uuid);
    t.exec(u, attribute);
    let vv = t.lit(m, "value");
    let g = t.lit(vv, "get");
    let u = t.arg(g, "uuid", ArgT::Uuid);
    t.exec(u, attribute);
    let sc = t.arg(u, "scale", ArgT::Double(f64::MIN, f64::MAX));
    t.exec(sc, attribute);
}

/// 엔티티가 가진 속성의 밑값 (1.16 기본값). isrv 가 아는 것만 — 그 밖은 no_attribute (미확인: 몹 종류별 속성 전부)
fn attr_base(srv: &Server, t: Target, id: &str) -> Option<f64> {
    let k = id.trim_start_matches("minecraft:");
    match t {
        // bfw.eM() createAttributes + aqm.cK()
        Target::Player(_) => Some(match k {
            "generic.max_health" => 20.0,
            "generic.knockback_resistance" | "generic.armor" | "generic.armor_toughness" | "generic.luck" => 0.0,
            "generic.movement_speed" => 0.1,
            "generic.attack_damage" => 1.0,
            "generic.attack_speed" => 4.0,
            _ => return None,
        }),
        Target::Mob(i) => match k {
            "generic.max_health" => Some(srv.mobs.list[i].max_health() as f64),
            _ => None,
        },
        _ => None,
    }
}

/// aqa.R() getName: 이름표가 있으면 그 글, 없으면 종류 이름 (플레이어는 프로필 이름) — 꾸밈 없는 성분
fn get_name(srv: &Server, t: Target) -> Value {
    match t {
        Target::Player(i) => json!({"text": srv.players[i].name}),
        Target::Mob(i) if !srv.mobs.list[i].custom_name.is_empty() => json!({"text": srv.mobs.list[i].custom_name}),
        _ => {
            let ty = super::sel::type16(srv, t);
            json!({"translate": format!("entity.{}", ty.replacen(':', ".", 1))})
        }
    }
}

/// aqa.R().getString() — 플레이어·이름표는 그 글. 종류 이름은 서버 언어(en_us)로 풀리지만 여기선 번역 키 그대로 (미확인)
fn get_name_str(srv: &Server, t: Target) -> String {
    let v = get_name(srv, t);
    v.get("text").and_then(|x| x.as_str()).map(str::to_string).unwrap_or_else(|| v["translate"].as_str().unwrap_or("").to_string())
}

fn attribute(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let t = one(srv, ctx, "target")?;
    let id = ctx.get("attribute").str().to_string();
    // 정품 wg: ☃.R() (getName) — 정품 1.16.5 서버 대조 {"text":"bot"}
    let name = get_name(srv, t);
    if !super::cmds::living(srv, t) {
        return Err(CmdErr::new("commands.attribute.failed.entity", &[name]));
    }
    let Some(base0) = attr_base(srv, t, &id) else {
        return Err(CmdErr::new("commands.attribute.failed.no_attribute", &[name, json!({"translate": format!("attribute.name.{}", id.trim_start_matches("minecraft:"))})]));
    };
    let key = (t.uuid(srv), id.clone());
    let aname = json!({"translate": format!("attribute.name.{}", id.trim_start_matches("minecraft:"))});
    let scale = match ctx.get("scale") {
        Val::Double(v) => *v,
        _ => 1.0,
    };
    let (base, mods) = ATTRS.with(|a| a.borrow().get(&key).cloned()).unwrap_or((None, vec![]));
    let base = base.unwrap_or(base0);
    let value = || {
        // AttributeInstance.calculateValue: 밑값 + 더하기 → ×(1+곱하기 밑) → ×(1+곱하기) 차례
        let mut v = base;
        for m in mods.iter().filter(|m| m.3 == 0) {
            v += m.2;
        }
        let mut w = v;
        for m in mods.iter().filter(|m| m.3 == 1) {
            w += v * m.2;
        }
        for m in mods.iter().filter(|m| m.3 == 2) {
            w *= 1.0 + m.2;
        }
        w
    };
    if has_lit(ctx, "modifier") {
        let Val::Uuid(u) = *ctx.get("uuid") else { return Ok(0) };
        let ustr = crate::level::uuid_string(u);
        if has_lit(ctx, "add") {
            if mods.iter().any(|m| m.0 == u) {
                return Err(CmdErr::new("commands.attribute.failed.modifier_already_present", &[s(&ustr), aname, name]));
            }
            // dg AttributeModifier.Operation: add 0 · multiply_base 1 · multiply 2
            let op = if has_lit(ctx, "multiply_base") {
                1
            } else if has_lit(ctx, "multiply") {
                2
            } else {
                0
            };
            let v = match ctx.get("value") {
                Val::Double(v) => *v,
                _ => 0.0,
            };
            let mname = ctx.get("name").str().to_string();
            ATTRS.with(|a| a.borrow_mut().entry(key).or_insert((None, vec![])).1.push((u, mname, v, op)));
            ok(out, &ctx.src, tr("commands.attribute.modifier.add.success", &[s(&ustr), aname, name]), false);
            return Ok(1);
        }
        if has_lit(ctx, "remove") {
            let had = ATTRS.with(|a| a.borrow_mut().get_mut(&key).map(|e| {
                let n = e.1.len();
                e.1.retain(|m| m.0 != u);
                n != e.1.len()
            }));
            if had != Some(true) {
                return Err(CmdErr::new("commands.attribute.failed.no_modifier", &[s(&ustr), aname, name]));
            }
            ok(out, &ctx.src, tr("commands.attribute.modifier.remove.success", &[s(&ustr), aname, name]), false);
            return Ok(1);
        }
        let Some(m) = mods.iter().find(|m| m.0 == u) else { return Err(CmdErr::new("commands.attribute.failed.no_modifier", &[s(&ustr), aname, name])) };
        let v = m.2 * scale;
        ok(out, &ctx.src, tr("commands.attribute.modifier.value.get.success", &[s(&ustr), aname, name, jd(m.2)]), false);
        return Ok(v as i32);
    }
    if has_lit(ctx, "base") {
        if has_lit(ctx, "set") {
            let v = match ctx.get("value") {
                Val::Double(v) => *v,
                _ => 0.0,
            };
            // 바꾼 밑값은 기억만 — 실제 체력·속도 효과는 미확인 (isrv 1.8 속성 체계와 안 이음)
            ATTRS.with(|a| a.borrow_mut().entry(key).or_insert((None, vec![])).0 = Some(v));
            ok(out, &ctx.src, tr("commands.attribute.base_value.set.success", &[aname, name, jd(v)]), false);
            return Ok(1);
        }
        ok(out, &ctx.src, tr("commands.attribute.base_value.get.success", &[aname, name, jd(base)]), false);
        return Ok((base * scale) as i32);
    }
    let v = value();
    ok(out, &ctx.src, tr("commands.attribute.value.get.success", &[aname, name, jd(v)]), false);
    Ok((v * scale) as i32)
}

// ───────── xk locate · xj locatebiome ─────────

/// (글자, 성공 문구 이름, 옛 1.12 locate 이름 — 같은 구조물만)
const STRUCTS: [(&str, &str, Option<&str>); 18] = [
    ("pillager_outpost", "Pillager_Outpost", None),
    ("mineshaft", "Mineshaft", Some("Mineshaft")),
    ("mansion", "Mansion", Some("Mansion")),
    ("jungle_pyramid", "Jungle_Pyramid", None),
    ("desert_pyramid", "Desert_Pyramid", None),
    ("igloo", "Igloo", None),
    ("ruined_portal", "Ruined_Portal", None),
    ("shipwreck", "Shipwreck", None),
    ("swamp_hut", "Swamp_Hut", None),
    ("stronghold", "Stronghold", Some("Stronghold")),
    ("monument", "Monument", Some("Monument")),
    ("ocean_ruin", "Ocean_Ruin", None),
    ("fortress", "Fortress", Some("Fortress")),
    ("endcity", "EndCity", Some("EndCity")),
    ("buried_treasure", "Buried_Treasure", None),
    ("village", "Village", Some("Village")),
    ("nether_fossil", "Nether_Fossil", None),
    ("bastion_remnant", "Bastion_Remnant", None),
];

/// xk.a: [x, ~, z] 초록 + 누르면 /tp @s x ~ z 제안 + 호버
fn coords_comp(x: i32, z: i32) -> Value {
    json!({"translate": "chat.square_brackets", "with": [{"translate": "chat.coordinates", "with": [s(x), "~", s(z)]}], "color": "green",
        "clickEvent": {"action": "suggest_command", "value": format!("/tp @s {x} ~ {z}")},
        "hoverEvent": {"action": "show_text", "contents": {"translate": "chat.coordinates.tooltip"}}})
}

fn locate(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let Some(&(key, label, old)) = STRUCTS.iter().find(|(l, ..)| has_lit(ctx, l)) else { return Ok(0) };
    let (sx, sz) = (ctx.src.pos.0.floor() as i32, ctx.src.pos.2.floor() as i32);
    let (x, z) = if srv.props.ver == crate::ver::SrvVer::V1_16_5 {
        srv.world.gen.locate116(key, sx, sz).ok_or_else(|| CmdErr::new("commands.locate.failed", &[]))?
    } else {
        let Some(old) = old else { return Err(CmdErr::new("commands.locate.failed", &[])) };
        let (_, lines) = legacy(srv, &ctx.src, &format!("locate {old}"));
        let Some(w) = legacy_with(&lines, "commands.locate.success") else { return Err(CmdErr::new("commands.locate.failed", &[])) };
        let num = |v: &Value| v.as_str().and_then(|t| t.parse::<i32>().ok()).or_else(|| v.as_i64().map(|n| n as i32)).unwrap_or(0);
        (num(&w[1]), num(&w[w.len() - 1]))
    };
    let dist = ((((x - sx) as f32).powi(2) + ((z - sz) as f32).powi(2)).sqrt()).floor() as i32;
    ok(out, &ctx.src, tr("commands.locate.success", &[s(label), coords_comp(x, z), s(dist)]), false);
    Ok(dist)
}

const BIOMES: [&str; 79] = [
    "ocean", "plains", "desert", "mountains", "forest", "taiga", "swamp", "river", "nether_wastes", "the_end", "frozen_ocean", "frozen_river", "snowy_tundra",
    "snowy_mountains", "mushroom_fields", "mushroom_field_shore", "beach", "desert_hills", "wooded_hills", "taiga_hills", "mountain_edge", "jungle", "jungle_hills",
    "jungle_edge", "deep_ocean", "stone_shore", "snowy_beach", "birch_forest", "birch_forest_hills", "dark_forest", "snowy_taiga", "snowy_taiga_hills",
    "giant_tree_taiga", "giant_tree_taiga_hills", "wooded_mountains", "savanna", "savanna_plateau", "badlands", "wooded_badlands_plateau", "badlands_plateau",
    "small_end_islands", "end_midlands", "end_highlands", "end_barrens", "warm_ocean", "lukewarm_ocean", "cold_ocean", "deep_warm_ocean", "deep_lukewarm_ocean",
    "deep_cold_ocean", "deep_frozen_ocean", "the_void", "sunflower_plains", "desert_lakes", "gravelly_mountains", "flower_forest", "taiga_mountains", "swamp_hills",
    "ice_spikes", "modified_jungle", "modified_jungle_edge", "tall_birch_forest", "tall_birch_hills", "dark_forest_hills", "snowy_taiga_mountains",
    "giant_spruce_taiga", "giant_spruce_taiga_hills", "modified_gravelly_mountains", "shattered_savanna", "shattered_savanna_plateau", "eroded_badlands",
    "modified_wooded_badlands_plateau", "modified_badlands_plateau", "bamboo_jungle", "bamboo_jungle_hills", "soul_sand_valley", "crimson_forest", "warped_forest",
    "basalt_deltas",
];

fn locatebiome(_srv: &mut Server, ctx: &Ctx, _out: &mut Out) -> R {
    let id = ctx.get("biome").str().to_string();
    let known = id.strip_prefix("minecraft:").is_some_and(|b| BIOMES.contains(&b));
    if !known {
        return Err(CmdErr::new("commands.locatebiome.invalid", &[s(&id)]));
    }
    // BiomeSource.findBiomeHorizontal(6400) — 1.16 생물군 원천은 wg1165 레인 몫 (미확인: 찾지 않고 못 찾음으로 답함)
    Err(CmdErr::new("commands.locatebiome.notFound", &[s(&id)]))
}

// ───────── xu recipe ─────────

fn recipe(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let list = players(srv, ctx, "targets")?;
    let give = has_lit(ctx, "give");
    let which = if ctx.has("recipe") { ctx.get("recipe").str().to_string() } else { "*".into() };
    let verb = if give { "give" } else { "take" };
    // 1.16 조합책(qm·rk) 은 isrv 에 1.12 것만 — 옛 1.12 recipe 몸통으로 (미확인: 1.16 조합책 패킷·1.13+ 조합법 id)
    let mut n = 0;
    for &i in &list {
        let (okk, lines) = legacy(srv, &ctx.src, &format!("recipe {verb} {} {which}", who(srv, Target::Player(i))));
        if okk {
            n += legacy_with(&lines, "commands.recipe.").and_then(|w| w.first().and_then(|v| v.as_str().and_then(|t| t.parse::<i32>().ok()).or_else(|| v.as_i64().map(|x| x as i32)))).unwrap_or(1);
        }
    }
    if n == 0 {
        return Err(CmdErr::new(if give { "commands.recipe.give.failed" } else { "commands.recipe.take.failed" }, &[]));
    }
    ok(out, &ctx.src, sm(srv, &format!("commands.recipe.{verb}.success"), &[s(n)], &pl(&list)), true);
    Ok(n)
}

// ───────── wf advancement ─────────

fn advancement_tree(t: &mut Tree) {
    let k = t.lit(0, "advancement");
    t.perm(k, 2);
    for v in ["grant", "revoke"] {
        let n = t.lit(k, v);
        let tg = t.arg(n, "targets", ArgT::Entity(false, true));
        let only = t.lit(tg, "only");
        let a = t.arg(only, "advancement", ArgT::Res);
        t.suggest(a, "minecraft:ask_server");
        t.exec(a, advancement);
        let c = t.arg(a, "criterion", ArgT::Greedy);
        t.suggest(c, "minecraft:ask_server");
        t.exec(c, advancement);
        for l in ["from", "until", "through"] {
            let x = t.lit(tg, l);
            let a = t.arg(x, "advancement", ArgT::Res);
            t.suggest(a, "minecraft:ask_server");
            t.exec(a, advancement);
        }
        let e = t.lit(tg, "everything");
        t.exec(e, advancement);
    }
}

fn advancement(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let list = players(srv, ctx, "targets")?;
    let grant = has_lit(ctx, "grant");
    let verb = if grant { "grant" } else { "revoke" };
    let n_adv = srv.dpack.adv.list.len();
    let pick: Vec<usize> = if has_lit(ctx, "everything") {
        (0..n_adv).collect()
    } else {
        let id = ctx.get("advancement").str().to_string();
        let Some(ai) = srv.dpack.adv.list.iter().position(|a| a.id == id) else { return Err(CmdErr::new("advancement.advancementNotFound", &[s(&id)])) };
        if ctx.has("criterion") {
            let crit = ctx.get("criterion").str().to_string();
            if !srv.dpack.adv.list[ai].criteria.iter().any(|c| c.0 == crit) {
                return Err(CmdErr::new("commands.advancement.criterionNotFound", &[crate::datapack::advance::chat_comp(srv, ai), s(&crit)]));
            }
            let mut n = 0;
            for &i in &list {
                let ch = if grant { crate::datapack::advance::award(srv, i, ai, &crit) } else { crate::datapack::advance::revoke(srv, i, ai, &crit) };
                n += ch as i32;
            }
            let ac = crate::datapack::advance::chat_comp(srv, ai);
            let to = if list.len() == 1 { name_comp(srv, Target::Player(list[0])) } else { s(list.len()) };
            let one = if list.len() == 1 { "one" } else { "many" };
            if n == 0 {
                return Err(CmdErr::new(&format!("commands.advancement.{verb}.criterion.to.{one}.failure"), &[s(&crit), ac, to]));
            }
            ok(out, &ctx.src, tr(&format!("commands.advancement.{verb}.criterion.to.{one}.success"), &[s(&crit), ac, to]), true);
            return Ok(n);
        }
        let parent = |a: usize| srv.dpack.adv.parent.get(a).copied().flatten();
        let mut v = Vec::new();
        let ancestors = has_lit(ctx, "until") || has_lit(ctx, "through");
        let descend = has_lit(ctx, "from") || has_lit(ctx, "through");
        if ancestors {
            let mut up = Vec::new();
            let mut p = parent(ai);
            while let Some(q) = p {
                up.push(q);
                p = parent(q);
            }
            up.reverse();
            v.extend(up);
        }
        v.push(ai);
        if descend {
            let mut stack = vec![ai];
            while let Some(q) = stack.pop() {
                for &c in srv.dpack.adv.children.get(q).map(|c| c.as_slice()).unwrap_or(&[]) {
                    v.push(c);
                    stack.push(c);
                }
            }
        }
        v
    };
    // wf.a.a(플레이어, 과제들): 과제마다 perform 이 참인 수
    let mut n = 0;
    for &i in &list {
        for &ai in &pick {
            let (done, got) = crate::datapack::advance::progress(srv, i, ai);
            let crits: Vec<String> = srv.dpack.adv.list[ai].criteria.iter().map(|c| c.0.clone()).collect();
            if grant {
                if done {
                    continue;
                }
                for c in crits.iter().filter(|c| !got.contains(c)) {
                    crate::datapack::advance::award(srv, i, ai, c);
                }
            } else {
                if got.is_empty() {
                    continue;
                }
                for c in &got {
                    crate::datapack::advance::revoke(srv, i, ai, c);
                }
            }
            n += 1;
        }
    }
    let (one_a, one_p) = (pick.len() == 1, list.len() == 1);
    let a0 = if one_a { crate::datapack::advance::chat_comp(srv, pick[0]) } else { s(pick.len()) };
    let p0 = if one_p { name_comp(srv, Target::Player(list[0])) } else { s(list.len()) };
    let key = format!("commands.advancement.{verb}.{}.to.{}", if one_a { "one" } else { "many" }, if one_p { "one" } else { "many" });
    if n == 0 {
        return Err(CmdErr::new(&format!("{key}.failure"), &[a0, p0]));
    }
    ok(out, &ctx.src, tr(&format!("{key}.success"), &[a0, p0]), true);
    Ok(n)
}

// ───────── yj spreadplayers ─────────

fn spreadplayers(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let list = ents(srv, ctx, "targets", true, false)?;
    let (cx, _, cz) = coords(ctx, "center").pos(&ctx.src);
    let d = float_or(ctx, "spreadDistance", 0.0);
    let m = float_or(ctx, "maxRange", 1.0);
    let teams = matches!(ctx.get("respectTeams"), Val::Bool(true));
    // 옛 1.12 몸통 (bg CommandSpreadPlayers) — `under` 최대 높이는 1.16 전용 (미확인: 높이 제한 없이 퍼뜨림)
    let names: Vec<String> = list.iter().map(|&t| who(srv, t)).collect();
    let line = format!("spreadplayers {cx} {cz} {d} {m} {teams} {}", names.join(" "));
    let (okk, lines) = legacy(srv, &ctx.src, &line);
    let kind = if teams { "teams" } else { "entities" };
    let (fx, fz) = (cx as f32, cz as f32);
    if !okk {
        let w = legacy_with(&lines, "commands.spreadplayers.failure").unwrap_or_default();
        let last = w.last().cloned().unwrap_or(s("0.00"));
        return Err(CmdErr::new(&format!("commands.spreadplayers.failed.{kind}"), &[s(list.len()), jf(fx), jf(fz), last]));
    }
    let w = legacy_with(&lines, "commands.spreadplayers.success").unwrap_or_default();
    let count = w.first().cloned().unwrap_or(s(list.len()));
    let avg = w.last().cloned().unwrap_or(s("0.00"));
    ok(out, &ctx.src, tr(&format!("commands.spreadplayers.success.{kind}"), &[count, jf(fx), jf(fz), avg]), true);
    Ok(list.len() as i32)
}

// ───────── yx worldborder ─────────

fn worldborder_tree(t: &mut Tree) {
    let k = t.lit(0, "worldborder");
    t.perm(k, 2);
    for l in ["add", "set"] {
        let n = t.lit(k, l);
        let d = t.arg(n, "distance", ArgT::Float(-6.0e7, 6.0e7));
        t.exec(d, worldborder);
        let tm = t.arg(d, "time", ArgT::Int(0, I));
        t.exec(tm, worldborder);
    }
    let c = t.lit(k, "center");
    let p = t.arg(c, "pos", ArgT::Vec2);
    t.exec(p, worldborder);
    let dm = t.lit(k, "damage");
    let a = t.lit(dm, "amount");
    let v = t.arg(a, "damagePerBlock", ArgT::Float(0.0, F));
    t.exec(v, worldborder);
    let b = t.lit(dm, "buffer");
    let v = t.arg(b, "distance", ArgT::Float(0.0, F));
    t.exec(v, worldborder);
    let g = t.lit(k, "get");
    t.exec(g, worldborder);
    let w = t.lit(k, "warning");
    let d = t.lit(w, "distance");
    let v = t.arg(d, "distance", ArgT::Int(0, I));
    t.exec(v, worldborder);
    let tm = t.lit(w, "time");
    let v = t.arg(tm, "time", ArgT::Int(0, I));
    t.exec(v, worldborder);
}

fn fmt(v: f64, p: usize) -> Value {
    s(format!("{v:.p$}"))
}

fn worldborder(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    if has_lit(ctx, "get") {
        let d = srv.border.current();
        ok(out, &ctx.src, tr("commands.worldborder.get", &[fmt(d, 0)]), false);
        return Ok((d + 0.5).floor() as i32);
    }
    if has_lit(ctx, "center") {
        let (x, _, z) = coords(ctx, "pos").pos(&ctx.src);
        if srv.border.center_x == x && srv.border.center_z == z {
            return Err(CmdErr::new("commands.worldborder.center.failed", &[]));
        }
        srv.border.center_x = x;
        srv.border.center_z = z;
        crate::worldborder::broadcast(srv, 2);
        ok(out, &ctx.src, tr("commands.worldborder.center.success", &[fmt(x, 2), fmt(z, 2)]), true);
        return Ok(0);
    }
    if has_lit(ctx, "damage") {
        let amount = has_lit(ctx, "amount");
        let v = float_or(ctx, if amount { "damagePerBlock" } else { "distance" }, 0.0) as f64;
        let cur = if amount { srv.border.damage } else { srv.border.buffer };
        if cur == v {
            return Err(CmdErr::new(if amount { "commands.worldborder.damage.amount.failed" } else { "commands.worldborder.damage.buffer.failed" }, &[]));
        }
        if amount {
            srv.border.damage = v;
        } else {
            srv.border.buffer = v;
        }
        ok(out, &ctx.src, tr(if amount { "commands.worldborder.damage.amount.success" } else { "commands.worldborder.damage.buffer.success" }, &[fmt(v, 2)]), true);
        return Ok(v as i32);
    }
    if has_lit(ctx, "warning") {
        let dist = has_lit(ctx, "distance");
        let v = ctx.get(if dist { "distance" } else { "time" }).int();
        let cur = if dist { srv.border.warning_dist } else { srv.border.warning_time };
        if cur == v {
            return Err(CmdErr::new(if dist { "commands.worldborder.warning.distance.failed" } else { "commands.worldborder.warning.time.failed" }, &[]));
        }
        if dist {
            srv.border.warning_dist = v;
            crate::worldborder::broadcast(srv, 5);
        } else {
            srv.border.warning_time = v;
            crate::worldborder::broadcast(srv, 4);
        }
        ok(out, &ctx.src, tr(if dist { "commands.worldborder.warning.distance.success" } else { "commands.worldborder.warning.time.success" }, &[s(v)]), true);
        return Ok(v);
    }
    // set / add (yx.a(출처, 크기, ms))
    let old = srv.border.current();
    let arg = float_or(ctx, "distance", 0.0) as f64;
    let secs = if ctx.has("time") { ctx.get("time").int() as i64 } else { 0 };
    let (new, ms) = if has_lit(ctx, "add") { (old + arg, srv.border.remaining_ms() + secs * 1000) } else { (arg, secs * 1000) };
    if old == new {
        return Err(CmdErr::new("commands.worldborder.set.failed.nochange", &[]));
    }
    if new < 1.0 {
        return Err(CmdErr::new("commands.worldborder.set.failed.small.", &[]));
    }
    if new > 6.0e7 {
        return Err(CmdErr::new("commands.worldborder.set.failed.big.", &[]));
    }
    if ms > 0 {
        srv.border.lerp(old, new, ms);
        crate::worldborder::broadcast(srv, 1);
        let key = if old > new { "commands.worldborder.set.shrink" } else { "commands.worldborder.set.grow" };
        ok(out, &ctx.src, tr(key, &[fmt(new, 1), s(ms / 1000)]), true);
    } else {
        srv.border.set_size(new);
        crate::worldborder::broadcast(srv, 0);
        ok(out, &ctx.src, tr("commands.worldborder.set.immediate", &[fmt(new, 1)]), true);
    }
    Ok((new - old) as i32)
}

// ───────── wm clone ─────────

fn clone_tree(t: &mut Tree) {
    let k = t.lit(0, "clone");
    t.perm(k, 2);
    let b = t.arg(k, "begin", ArgT::BlockPos);
    let e = t.arg(b, "end", ArgT::BlockPos);
    let d = t.arg(e, "destination", ArgT::BlockPos);
    t.exec(d, clone);
    for m in ["replace", "masked"] {
        let x = t.lit(d, m);
        t.exec(x, clone);
        for l in ["force", "move", "normal"] {
            let y = t.lit(x, l);
            t.exec(y, clone);
        }
    }
    let f = t.lit(d, "filtered");
    let p = t.arg(f, "filter", ArgT::BlockPred);
    t.exec(p, clone);
    for l in ["force", "move", "normal"] {
        let y = t.lit(p, l);
        t.exec(y, clone);
    }
}

fn clone(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    // 정품 wm: ek.a(ctx, "begin"/"end"/"destination") getLoadedBlockPos 를 먼저 (정품 1.16.5 서버 대조: 먼 끝점은 toobig 보다 unloaded)
    let a = super::cmds::loaded(srv, ctx, "begin")?;
    let b = super::cmds::loaded(srv, ctx, "end")?;
    let d = super::cmds::loaded(srv, ctx, "destination")?;
    let lo = (a.0.min(b.0), a.1.min(b.1), a.2.min(b.2));
    let hi = (a.0.max(b.0), a.1.max(b.1), a.2.max(b.2));
    let size = (hi.0 - lo.0, hi.1 - lo.1, hi.2 - lo.2);
    let dhi = (d.0 + size.0, d.1 + size.1, d.2 + size.2);
    let mode = ["force", "move"].into_iter().find(|l| has_lit(ctx, l)).unwrap_or("normal");
    // CloneMode.canOverlap: force·move 만
    let overlap = d.0 <= hi.0 && dhi.0 >= lo.0 && d.1 <= hi.1 && dhi.1 >= lo.1 && d.2 <= hi.2 && dhi.2 >= lo.2;
    if mode == "normal" && overlap {
        return Err(CmdErr::new("commands.clone.overlap", &[]));
    }
    let vol = (size.0 as i64 + 1) * (size.1 as i64 + 1) * (size.2 as i64 + 1);
    if vol > 32768 {
        return Err(CmdErr::new("commands.clone.toobig", &[s(32768), s(vol)]));
    }
    let loaded = |p: (i32, i32, i32), q: (i32, i32, i32)| {
        super::cmds::in_world(p.1) && super::cmds::in_world(q.1) && (p.0 >> 4..=q.0 >> 4).all(|cx| (p.2 >> 4..=q.2 >> 4).all(|cz| srv.world.is_loaded(cx, cz)))
    };
    if !loaded(lo, hi) || !loaded(d, dhi) {
        return Err(CmdErr::new("argument.pos.unloaded", &[]));
    }
    let mask = if has_lit(ctx, "masked") {
        "masked".to_string()
    } else if has_lit(ctx, "filtered") {
        // 옛 clone filtered <블록> [meta] — 속성을 다 정한 맞춤은 meta 까지, 일부만은 블록만, 태그는 미확인(실패)
        let t = super::data::table();
        match ctx.get("filter") {
            Val::BlockPred(bi, props, _) => {
                let bl = &t.blocks[*bi];
                let st = if props.len() == bl.props.len() {
                    let mut v = t.decode(bl.default).map(|(_, v)| v).unwrap_or_default();
                    for (p, x) in props {
                        v[*p] = *x;
                    }
                    Some(bl.state(&v))
                } else {
                    None
                };
                match st.and_then(super::cmds::legacy_block).or_else(|| super::cmds::legacy_block(bl.default).map(|(id, _)| (id, u16::MAX))) {
                    Some((id, meta)) if meta != u16::MAX => format!("filtered {mode} {} {meta}", super::cmds::bname(id)),
                    Some((id, _)) => format!("filtered {mode} {}", super::cmds::bname(id)),
                    None => return Err(CmdErr::new("commands.clone.failed", &[])),
                }
            }
            _ => return Err(CmdErr::new("commands.clone.failed", &[])),
        }
    } else {
        "replace".to_string()
    };
    let line = if mask.starts_with("filtered") {
        format!("clone {} {} {} {} {} {} {} {} {} {mask}", lo.0, lo.1, lo.2, hi.0, hi.1, hi.2, d.0, d.1, d.2)
    } else {
        format!("clone {} {} {} {} {} {} {} {} {} {mask} {mode}", lo.0, lo.1, lo.2, hi.0, hi.1, hi.2, d.0, d.1, d.2)
    };
    let (okk, lines) = legacy(srv, &ctx.src, &line);
    let n = legacy_with(&lines, "commands.clone.success").and_then(|w| w.first().and_then(|v| v.as_str().and_then(|t| t.parse::<i32>().ok()).or_else(|| v.as_i64().map(|x| x as i32))));
    match (okk, n) {
        (true, Some(n)) if n > 0 => {
            ok(out, &ctx.src, tr("commands.clone.success", &[s(n)]), true);
            Ok(n)
        }
        _ => Err(CmdErr::new("commands.clone.failed", &[])),
    }
}

// ───────── xw replaceitem ─────────

fn replaceitem(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let slot = ctx.get("slot").int();
    let Val::Item(name, nbt) = ctx.get("item").clone() else { return Ok(0) };
    let count = if ctx.has("count") { ctx.get("count").int() } else { 1 };
    let Some((id, meta)) = item_of(&name) else { return Err(CmdErr::new("argument.item.id.invalid", &[s(&name)])) };
    // ---- bug1165 ---- 1.16 꼴 {…} → 서버 안 꼴
    let (nbt_in, dmg) = super::cmds::tag_in(&name, &nbt);
    let tail = format!("{} {count} {} {}", super::cmds::iname(id), dmg.map_or(meta, |d| d as i32), super::cmds::snbt_legacy(&nbt_in));
    let ic = item_comp(&name, count, &nbt);
    if has_lit(ctx, "block") {
        let (x, y, z) = super::cmds::loaded(srv, ctx, "pos")?;
        if crate::tile::get_nbt(srv, x, y, z).is_none() {
            return Err(CmdErr::new("commands.replaceitem.block.failed", &[]));
        }
        if !legacy(srv, &ctx.src, format!("replaceitem block {x} {y} {z} {} {tail}", slot12(slot)).trim_end()).0 {
            return Err(CmdErr::new("commands.replaceitem.slot.inapplicable", &[s(slot)]));
        }
        ok(out, &ctx.src, tr("commands.replaceitem.block.success", &[s(x), s(y), s(z), ic]), true);
        return Ok(1);
    }
    let list = ents(srv, ctx, "targets", true, false)?;
    let mut done = Vec::new();
    for &t in &list {
        if legacy(srv, &ctx.src, format!("replaceitem entity {} {} {tail}", who(srv, t), slot12(slot)).trim_end()).0 {
            done.push(t);
        }
    }
    if done.is_empty() {
        return Err(CmdErr::new("commands.replaceitem.entity.failed", &[ic, s(slot)]));
    }
    let c = if done.len() == 1 {
        tr("commands.replaceitem.entity.success.single", &[name_comp(srv, done[0]), ic])
    } else {
        tr("commands.replaceitem.entity.success.multiple", &[s(done.len()), ic])
    };
    ok(out, &ctx.src, c, true);
    Ok(done.len() as i32)
}

// ───────── xl loot ─────────

fn loot_sources(t: &mut Tree, at: usize) {
    let f = t.lit(at, "fish");
    let tb = t.arg(f, "loot_table", ArgT::Res);
    t.suggest(tb, "minecraft:ask_server");
    let p = t.arg(tb, "pos", ArgT::BlockPos);
    t.exec(p, loot);
    let tool = t.arg(p, "tool", ArgT::Item);
    t.exec(tool, loot);
    for h in ["mainhand", "offhand"] {
        let x = t.lit(p, h);
        t.exec(x, loot);
    }
    let l = t.lit(at, "loot");
    let tb = t.arg(l, "loot_table", ArgT::Res);
    t.suggest(tb, "minecraft:ask_server");
    t.exec(tb, loot);
    let k = t.lit(at, "kill");
    let tg = t.arg(k, "target", ArgT::Entity(true, false));
    t.exec(tg, loot);
    let m = t.lit(at, "mine");
    let p = t.arg(m, "pos", ArgT::BlockPos);
    t.exec(p, loot);
    let tool = t.arg(p, "tool", ArgT::Item);
    t.exec(tool, loot);
    for h in ["mainhand", "offhand"] {
        let x = t.lit(p, h);
        t.exec(x, loot);
    }
}

fn loot_tree(t: &mut Tree) {
    let k = t.lit(0, "loot");
    t.perm(k, 2);
    let r = t.lit(k, "replace");
    let e = t.lit(r, "entity");
    let tg = t.arg(e, "entities", ArgT::Entity(false, false));
    let sl = t.arg(tg, "slot", ArgT::ItemSlot);
    loot_sources(t, sl);
    let c = t.arg(sl, "count", ArgT::Int(0, I));
    loot_sources(t, c);
    let b = t.lit(r, "block");
    let p = t.arg(b, "targetPos", ArgT::BlockPos);
    let sl = t.arg(p, "slot", ArgT::ItemSlot);
    loot_sources(t, sl);
    let c = t.arg(sl, "count", ArgT::Int(0, I));
    loot_sources(t, c);
    let i = t.lit(k, "insert");
    let p = t.arg(i, "targetPos", ArgT::BlockPos);
    loot_sources(t, p);
    let g = t.lit(k, "give");
    let pl = t.arg(g, "players", ArgT::Entity(false, true));
    loot_sources(t, pl);
    let sp = t.lit(k, "spawn");
    let p = t.arg(sp, "targetPos", ArgT::Vec3);
    loot_sources(t, p);
}

/// 출처마다 떨굴 것 (아이템들, 표 이름 — kill·mine 만 표 이름을 문구에 넣는다)
fn loot_items(srv: &mut Server, ctx: &Ctx) -> Result<(Vec<crate::proto::Item>, Option<String>), CmdErr> {
    let Some(act) = crate::datapack::active() else { return Ok((vec![], None)) };
    let mut r = crate::jrand::JRandom::new(srv.rand() as i64);
    let held = |srv: &Server, off: bool| -> Result<Option<crate::proto::Item>, CmdErr> {
        let Some(Target::Player(i)) = ctx.src.ent else { return Err(CmdErr::new("permissions.requires.entity", &[])) };
        let it = if off { srv.players[i].inv.offhand.clone() } else { srv.players[i].inv.held_item().cloned() };
        Ok(it)
    };
    let tool = if has_lit(ctx, "mainhand") || has_lit(ctx, "offhand") {
        let it = held(srv, has_lit(ctx, "offhand"))?;
        if it.is_none() {
            let who = ctx.src.ent.map(|t| name_comp(srv, t)).unwrap_or(json!(""));
            return Err(CmdErr::new("commands.drop.no_held_items", &[who]));
        }
        it
    } else if let Val::Item(name, nbt) = ctx.get("tool") {
        item_of(name).map(|(id, m)| crate::proto::Item { id: id as i16, count: 1, damage: m as i16, tag: nbt.clone() })
    } else {
        None
    };
    if has_lit(ctx, "kill") {
        let t = one(srv, ctx, "target")?;
        let ty = super::sel::type16(srv, t);
        let table = format!("minecraft:entities/{}", ty.trim_start_matches("minecraft:"));
        if !crate::datapack::loot::has(&table) {
            return Err(CmdErr::new("commands.drop.no_loot_table", &[name_comp(srv, t)]));
        }
        let killer = ctx.src.ent.map(|e| super::sel::type16(srv, e));
        let lctx = crate::datapack::pred::Ctx { this_kind: Some(ty), killer_kind: killer, by_player: matches!(ctx.src.ent, Some(Target::Player(_))), ..Default::default() };
        return Ok((crate::datapack::loot::roll(&table, &lctx, &mut r, &act), Some(table)));
    }
    if has_lit(ctx, "mine") {
        let (x, y, z) = coords(ctx, "pos").block(&ctx.src);
        let raw = srv.world.get(x, y, z);
        let name = crate::datapack::tags::block_name16(raw).unwrap_or("minecraft:air").to_string();
        let table = format!("minecraft:blocks/{}", name.trim_start_matches("minecraft:"));
        let lctx = crate::datapack::pred::Ctx { tool: tool.clone(), block: Some(raw), ..Default::default() };
        let items = crate::datapack::loot::roll(&table, &lctx, &mut r, &act);
        return Ok((items, Some(table)));
    }
    let table = ctx.get("loot_table").str().to_string();
    let lctx = crate::datapack::pred::Ctx { tool, this_kind: ctx.src.ent.map(|e| super::sel::type16(srv, e)), ..Default::default() };
    Ok((crate::datapack::loot::roll(&table, &lctx, &mut r, &act), None))
}

fn loot(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let (items, table) = loot_items(srv, ctx)?;
    let mut done: Vec<crate::proto::Item> = Vec::new();
    if has_lit(ctx, "give") {
        let list = players(srv, ctx, "players")?;
        for it in &items {
            for &i in &list {
                let line = format!("give {} {} {} {} {}", srv.players[i].name, super::cmds::iname(it.id as i32), it.count, it.damage, super::cmds::snbt_legacy(&it.tag));
                if legacy(srv, &ctx.src, line.trim_end()).0 {
                    done.push(it.clone());
                }
            }
        }
    } else if has_lit(ctx, "spawn") {
        let (x, y, z) = coords(ctx, "targetPos").pos(&ctx.src);
        for it in &items {
            crate::entity::spawn_item(srv, x, y, z, it.clone(), true);
            done.push(it.clone());
        }
    } else {
        // insert · replace (블록 칸·엔티티 칸) — 칸 넣기 몸통은 미확인 (옛 replaceitem 로 첫 칸부터)
        let slot = ctx.get("slot").int();
        let n = if ctx.has("count") { ctx.get("count").int() as usize } else { items.len() };
        if has_lit(ctx, "entity") {
            let list = ents(srv, ctx, "entities", true, false)?;
            for (k, it) in items.iter().take(n).enumerate() {
                for &t in &list {
                    let line = format!("replaceitem entity {} {} {} {} {} {}", who(srv, t), slot12(slot + k as i32), super::cmds::iname(it.id as i32), it.count, it.damage, super::cmds::snbt_legacy(&it.tag));
                    if legacy(srv, &ctx.src, line.trim_end()).0 {
                        done.push(it.clone());
                    }
                }
            }
        } else {
            return Err(CmdErr::new("commands.replaceitem.block.failed", &[]));
        }
    }
    // xl 콜백: 하나면 [수, 이름], 여럿이면 [수] — kill·mine 은 _with_table [.., 표]
    let c = match (done.len(), &table) {
        (1, None) => tr("commands.drop.success.single", &[s(done[0].count), item_comp(&item_name(done[0].id, done[0].damage), done[0].count as i32, &done[0].tag)]),
        (1, Some(tb)) => tr("commands.drop.success.single_with_table", &[s(done[0].count), item_comp(&item_name(done[0].id, done[0].damage), done[0].count as i32, &done[0].tag), s(tb)]),
        (n, None) => tr("commands.drop.success.multiple", &[s(n)]),
        (n, Some(tb)) => tr("commands.drop.success.multiple_with_table", &[s(n), s(tb)]),
    };
    ok(out, &ctx.src, c, false);
    Ok(done.len() as i32)
}
