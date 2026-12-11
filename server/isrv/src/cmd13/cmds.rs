//! 1.16.5 명령 나무와 몸통. 정품 클래스: xh kill · yk say · yp tag · xd gamerule · ys time · yv weather · xc gamemode · wu effect ·
//! xe give · ye setblock · wz fill · ym summon · yq teleport · yy/zb data · wx execute.
//! 효과는 isrv 옛 명령(정품 1.8/1.12 대조 끝난 몸통)을 속 명령으로 불러 쓴다 — `legacy()`.

use super::args::{ArgT, Coords, Val};
use super::data::{nbt_compare, table, Holder, NbtPath};
use super::reader::{s, CmdErr};
use super::tree::{Ctx, Out, Tree};
use super::{name_comp, ok, tr, Src, Store};
use crate::cmd_sel::Target;
use crate::nbt::{Compound, Tag};
use crate::server::Server;
use serde_json::{json, Value};
use std::sync::OnceLock;

type R = Result<i32, CmdErr>;

pub fn tree() -> &'static Tree {
    static T: OnceLock<Tree> = OnceLock::new();
    T.get_or_init(build)
}

// ───────── 도움 ─────────

/// 옛 명령 몸통을 속 명령으로 (출력은 버리고 성공 여부만)
pub fn legacy(srv: &mut Server, src: &Src, line: &str) -> (bool, Vec<String>) {
    let out = crate::ver::internal(|| crate::cmd::run_at_perm(srv, src.me, None, line, src.pos));
    (!crate::cmd::failed(&out), out)
}

/// 옛 명령에 넘길 이름 (플레이어 이름 / 엔티티 UUID)
pub(crate) fn who(srv: &Server, t: Target) -> String {
    match t {
        Target::Player(i) => srv.players[i].name.clone(),
        _ => t.uuid_name(srv),
    }
}

pub(crate) fn sel_of<'a>(ctx: &'a Ctx, name: &str) -> &'a super::sel::Sel13 {
    match ctx.get(name) {
        Val::Entity(s) => s,
        _ => panic!("cmd13: {name} 는 엔티티 인수가 아님"),
    }
}

/// fa.a(db) checkPermissions + 찾기. `need` = 비면 오류 (getEntities / getPlayers). getOptionalEntities 는 need=false
pub fn ents(srv: &Server, ctx: &Ctx, name: &str, need: bool, players: bool) -> Result<Vec<Target>, CmdErr> {
    let sel = sel_of(ctx, name);
    if sel.uses_selector && ctx.src.perm < 2 {
        return Err(CmdErr::new("argument.entity.selector.not_allowed", &[]));
    }
    let v = sel.find(srv, &ctx.src);
    if need && v.is_empty() {
        let k = if players { "argument.entity.notfound.player" } else { "argument.entity.notfound.entity" };
        return Err(CmdErr::new(k, &[]));
    }
    Ok(v)
}

pub fn one(srv: &Server, ctx: &Ctx, name: &str) -> Result<Target, CmdErr> {
    Ok(ents(srv, ctx, name, true, false)?[0])
}

pub fn has_lit(ctx: &Ctx, lit: &str) -> bool {
    let t = tree();
    ctx.nodes.iter().any(|&n| matches!(t.nodes[n].kind, super::tree::Kind::Lit(l) if l == lit))
}

pub(crate) fn entity_src(ctx: &Ctx) -> Result<Target, CmdErr> {
    ctx.src.ent.ok_or_else(|| CmdErr::new("permissions.requires.entity", &[]))
}

pub(crate) fn coords<'a>(ctx: &'a Ctx, name: &str) -> &'a Coords {
    match ctx.get(name) {
        Val::Coords(c) => c,
        _ => panic!("cmd13: {name} 는 좌표가 아님"),
    }
}

/// ComponentUtils.formatList(…, f): 하나면 그것, 여럿이면 ", "(회색) 로 잇기
pub(crate) fn format_list(items: Vec<Value>) -> Value {
    match items.len() {
        0 => json!({"text": ""}),
        1 => items.into_iter().next().unwrap(),
        _ => {
            let mut extra = Vec::new();
            for (i, c) in items.into_iter().enumerate() {
                if i > 0 {
                    extra.push(json!({"text": ", ", "color": "gray"}));
                }
                extra.push(c);
            }
            json!({"text": "", "extra": extra})
        }
    }
}

/// 1.16 상태 번호 → 옛 (id, meta). 0 이 아닌 블록이 0 으로 바뀌면 1.8/1.12 에 없는 블록
pub(crate) fn legacy_block(state: u32) -> Option<(u16, u16)> {
    let t = table();
    let raw = *t.raw.get(state as usize)?;
    let (b, _) = t.decode(state)?;
    if raw == 0 && b.name != "minecraft:air" {
        return None;
    }
    Some((raw >> 4, raw & 15))
}

/// 옛 명령이 받는 블록 이름 (옛 명령은 숫자 id 를 안 받는다 — cmd_build::block_arg)
pub(crate) fn bname(id: u16) -> String {
    let r = crate::block::row(id);
    let n = if r.known { r.name } else { crate::v1122::blocks::row(id).map_or("air", |r| r.name) };
    format!("minecraft:{n}")
}

pub(crate) fn iname(id: i32) -> String {
    let n = crate::block::item(id).map_or("air", |r| r.name);
    // ---- fin1165 ---- 이름이 다른 번호로 풀리면(1.16 확장 pumpkin·stone_stairs ↔ 1.8 조각한 호박 86·조약돌 계단 67) 번호 그대로 —
    // 옛 명령의 getItemByText 는 Item.getByNameOrId 라 숫자도 받는다 (전수 대조: give pumpkin 이 조각한 호박이 됨)
    if crate::block::item_by_name(n).is_some_and(|r| r.id as i32 != id) {
        return id.to_string();
    }
    format!("minecraft:{n}")
}

pub(crate) fn snbt_legacy(c: &Option<Compound>) -> String {
    c.as_ref().map(|c| super::snbt::to_string(&Tag::Compound(c.clone()))).unwrap_or_default()
}

// ───────── 나무 ─────────

fn build() -> Tree {
    let mut t = Tree::new();
    let int = |lo, hi| ArgT::Int(lo, hi);

    // xh kill
    let k = t.lit(0, "kill");
    t.perm(k, 2);
    t.exec(k, kill);
    let a = t.arg(k, "targets", ArgT::Entity(false, false));
    t.exec(a, kill);

    // yk say
    let k = t.lit(0, "say");
    t.perm(k, 2);
    let a = t.arg(k, "message", ArgT::Message);
    t.exec(a, say);

    // yp tag
    let k = t.lit(0, "tag");
    t.perm(k, 2);
    let a = t.arg(k, "targets", ArgT::Entity(false, false));
    for l in ["add", "remove"] {
        let n = t.lit(a, l);
        let v = t.arg(n, "name", ArgT::Word);
        // ---- iscmd2 ---- yn: remove 에만 .suggests(그 엔티티들의 꼬리표) → S11 ask_server
        if l == "remove" {
            t.suggest(v, "minecraft:ask_server");
        }
        t.exec(v, tag_mod);
    }
    let n = t.lit(a, "list");
    t.exec(n, tag_list);

    // xd gamerule
    let k = t.lit(0, "gamerule");
    t.perm(k, 2);
    for &(name, def) in RULES {
        let n = t.lit(k, name);
        t.exec(n, gamerule);
        let v = t.arg(n, "value", if def.parse::<i32>().is_ok() { int(i32::MIN, i32::MAX) } else { ArgT::Bool });
        t.exec(v, gamerule);
    }

    // ys time
    let k = t.lit(0, "time");
    t.perm(k, 2);
    let set = t.lit(k, "set");
    for l in ["day", "noon", "night", "midnight"] {
        let n = t.lit(set, l);
        t.exec(n, time_set);
    }
    let v = t.arg(set, "time", ArgT::Time);
    t.exec(v, time_set);
    let add = t.lit(k, "add");
    let v = t.arg(add, "time", ArgT::Time);
    t.exec(v, time_add);
    let q = t.lit(k, "query");
    for l in ["daytime", "gametime", "day"] {
        let n = t.lit(q, l);
        t.exec(n, time_query);
    }

    // yv weather
    let k = t.lit(0, "weather");
    t.perm(k, 2);
    for l in ["clear", "rain", "thunder"] {
        let n = t.lit(k, l);
        t.exec(n, weather);
        let v = t.arg(n, "duration", int(0, 1_000_000));
        t.exec(v, weather);
    }

    // xc gamemode
    let k = t.lit(0, "gamemode");
    t.perm(k, 2);
    for l in ["survival", "creative", "adventure", "spectator"] {
        let n = t.lit(k, l);
        t.exec(n, gamemode);
        let v = t.arg(n, "target", ArgT::Entity(false, true));
        t.exec(v, gamemode);
    }

    // wu effect
    let k = t.lit(0, "effect");
    t.perm(k, 2);
    let c = t.lit(k, "clear");
    t.exec(c, effect_clear);
    let tg = t.arg(c, "targets", ArgT::Entity(false, false));
    t.exec(tg, effect_clear);
    let e = t.arg(tg, "effect", ArgT::Effect);
    t.exec(e, effect_clear);
    let g = t.lit(k, "give");
    let tg = t.arg(g, "targets", ArgT::Entity(false, false));
    let e = t.arg(tg, "effect", ArgT::Effect);
    t.exec(e, effect_give);
    let sec = t.arg(e, "seconds", int(1, 1_000_000));
    t.exec(sec, effect_give);
    let amp = t.arg(sec, "amplifier", int(0, 255));
    t.exec(amp, effect_give);
    let hide = t.arg(amp, "hideParticles", ArgT::Bool);
    t.exec(hide, effect_give);

    // xe give
    let k = t.lit(0, "give");
    t.perm(k, 2);
    let tg = t.arg(k, "targets", ArgT::Entity(false, true));
    let it = t.arg(tg, "item", ArgT::Item);
    t.exec(it, give);
    let n = t.arg(it, "count", int(1, i32::MAX));
    t.exec(n, give);

    // ye setblock
    let k = t.lit(0, "setblock");
    t.perm(k, 2);
    let p = t.arg(k, "pos", ArgT::BlockPos);
    let b = t.arg(p, "block", ArgT::Block);
    t.exec(b, setblock);
    for l in ["destroy", "keep", "replace"] {
        let n = t.lit(b, l);
        t.exec(n, setblock);
    }

    // wz fill
    let k = t.lit(0, "fill");
    t.perm(k, 2);
    let f = t.arg(k, "from", ArgT::BlockPos);
    let to = t.arg(f, "to", ArgT::BlockPos);
    let b = t.arg(to, "block", ArgT::Block);
    t.exec(b, fill);
    let rep = t.lit(b, "replace");
    t.exec(rep, fill);
    let flt = t.arg(rep, "filter", ArgT::BlockPred);
    t.exec(flt, fill);
    for l in ["keep", "outline", "hollow", "destroy"] {
        let n = t.lit(b, l);
        t.exec(n, fill);
    }

    // ym summon
    let k = t.lit(0, "summon");
    t.perm(k, 2);
    let e = t.arg(k, "entity", ArgT::EntityType);
    t.exec(e, summon);
    let p = t.arg(e, "pos", ArgT::Vec3);
    t.exec(p, summon);
    let n = t.arg(p, "nbt", ArgT::Compound);
    t.exec(n, summon);

    // yq teleport (+ tp 넘김)
    let k = t.lit(0, "teleport");
    t.perm(k, 2);
    let loc = t.arg(k, "location", ArgT::Vec3);
    t.exec(loc, teleport);
    let dst = t.arg(k, "destination", ArgT::Entity(true, false));
    t.exec(dst, teleport);
    let tg = t.arg(k, "targets", ArgT::Entity(false, false));
    let loc = t.arg(tg, "location", ArgT::Vec3);
    t.exec(loc, teleport);
    // ---- iscmd2 ---- yq: <rotation> · facing <facingLocation> · facing entity <facingEntity> [<facingAnchor>]
    let rot = t.arg(loc, "rotation", ArgT::Rotation);
    t.exec(rot, teleport);
    let fc = t.lit(loc, "facing");
    let fl = t.arg(fc, "facingLocation", ArgT::Vec3);
    t.exec(fl, teleport);
    let fe = t.lit(fc, "entity");
    let fen = t.arg(fe, "facingEntity", ArgT::Entity(true, false));
    t.exec(fen, teleport);
    let fa = t.arg(fen, "facingAnchor", ArgT::Anchor);
    t.exec(fa, teleport);
    let dst = t.arg(tg, "destination", ArgT::Entity(true, false));
    t.exec(dst, teleport);
    let tp = t.lit(0, "tp");
    t.perm(tp, 2);
    t.redirect(tp, k, None, false);

    // yy data (entity / block / storage) — ---- iscmd2 ---- storage·modify 동사 전부 (정품 yy: 동사마다 zb·za·zc 세 그릇)
    let k = t.lit(0, "data");
    t.perm(k, 2);
    for (verb, f) in [("get", data_get as super::tree::Exec), ("merge", data_merge), ("remove", data_remove), ("modify", data_modify)] {
        let v = t.lit(k, verb);
        for kind in ["entity", "block", "storage"] {
            let h = t.lit(v, kind);
            let tg = match kind {
                "entity" => t.arg(h, "target", ArgT::Entity(true, false)),
                "block" => t.arg(h, "targetPos", ArgT::BlockPos),
                _ => {
                    let a = t.arg(h, "target", ArgT::Res);
                    t.suggest(a, "minecraft:ask_server");
                    a
                }
            };
            match verb {
                "get" => {
                    t.exec(tg, f);
                    let p = t.arg(tg, "path", ArgT::NbtPath);
                    t.exec(p, f);
                    let sc = t.arg(p, "scale", ArgT::Double(f64::MIN, f64::MAX));
                    t.exec(sc, f);
                }
                "merge" => {
                    let n = t.arg(tg, "nbt", ArgT::Compound);
                    t.exec(n, f);
                }
                "remove" => {
                    let p = t.arg(tg, "path", ArgT::NbtPath);
                    t.exec(p, f);
                }
                _ => {
                    let p = t.arg(tg, "targetPath", ArgT::NbtPath);
                    for op in ["append", "insert", "merge", "prepend", "set"] {
                        let o = t.lit(p, op);
                        let at = if op == "insert" { t.arg(o, "index", int(i32::MIN, i32::MAX)) } else { o };
                        let from = t.lit(at, "from");
                        for sk in ["block", "entity", "storage"] {
                            let l = t.lit(from, sk);
                            let src = match sk {
                                "block" => t.arg(l, "sourcePos", ArgT::BlockPos),
                                "entity" => t.arg(l, "source", ArgT::Entity(true, false)),
                                _ => {
                                    let a = t.arg(l, "source", ArgT::Res);
                                    t.suggest(a, "minecraft:ask_server");
                                    a
                                }
                            };
                            t.exec(src, f);
                            let sp = t.arg(src, "sourcePath", ArgT::NbtPath);
                            t.exec(sp, f);
                        }
                        let val = t.lit(at, "value");
                        let vv = t.arg(val, "value", ArgT::NbtTag);
                        t.exec(vv, f);
                    }
                }
            }
        }
    }

    build_execute(&mut t);
    // 다른 레인이 붙인 명령 (cmd13/extra.rs)
    for f in super::extra::EXTRA {
        f(&mut t);
    }
    t
}

/// wx execute
fn build_execute(t: &mut Tree) {
    let ex = t.lit(0, "execute");
    t.perm(ex, 2);
    let run = t.lit(ex, "run");
    t.redirect(run, 0, None, false);
    // as / at
    let n = t.lit(ex, "as");
    let a = t.arg(n, "targets", ArgT::Entity(false, false));
    t.redirect(a, ex, Some(m_as), true);
    let n = t.lit(ex, "at");
    let a = t.arg(n, "targets", ArgT::Entity(false, false));
    t.redirect(a, ex, Some(m_at), true);
    // positioned
    let n = t.lit(ex, "positioned");
    let a = t.arg(n, "pos", ArgT::Vec3);
    t.redirect(a, ex, Some(m_positioned), false);
    let asn = t.lit(n, "as");
    let a = t.arg(asn, "targets", ArgT::Entity(false, false));
    t.redirect(a, ex, Some(m_positioned_as), true);
    // rotated
    let n = t.lit(ex, "rotated");
    let a = t.arg(n, "rot", ArgT::Rotation);
    t.redirect(a, ex, Some(m_rotated), false);
    let asn = t.lit(n, "as");
    let a = t.arg(asn, "targets", ArgT::Entity(false, false));
    t.redirect(a, ex, Some(m_rotated_as), true);
    // align / anchored
    let n = t.lit(ex, "align");
    let a = t.arg(n, "axes", ArgT::Swizzle);
    t.redirect(a, ex, Some(m_align), false);
    let n = t.lit(ex, "anchored");
    let a = t.arg(n, "anchor", ArgT::Anchor);
    t.redirect(a, ex, Some(m_anchored), false);
    // ---- iscmd2 ---- facing <pos> · facing entity <targets> <anchor> · in <dimension>
    let n = t.lit(ex, "facing");
    let a = t.arg(n, "pos", ArgT::Vec3);
    t.redirect(a, ex, Some(m_facing), false);
    let fe = t.lit(n, "entity");
    let tg = t.arg(fe, "targets", ArgT::Entity(false, false));
    let an = t.arg(tg, "anchor", ArgT::Anchor);
    t.redirect(an, ex, Some(m_facing_entity), true);
    let n = t.lit(ex, "in");
    let a = t.arg(n, "dimension", ArgT::Dimension);
    t.redirect(a, ex, Some(m_in), false);
    // if / unless
    for l in ["if", "unless"] {
        let c = t.lit(ex, l);
        let e = t.lit(c, "entity");
        let a = t.arg(e, "entities", ArgT::Entity(false, false));
        cond_node(t, a, ex);
        let b = t.lit(c, "block");
        let p = t.arg(b, "pos", ArgT::BlockPos);
        let a = t.arg(p, "block", ArgT::BlockPred);
        cond_node(t, a, ex);
        let sc = t.lit(c, "score");
        let tg = t.arg(sc, "target", ArgT::ScoreHolder(true));
        let to = t.arg(tg, "targetObjective", ArgT::Objective);
        for op in ["<", "<=", "=", ">", ">="] {
            let o = t.lit(to, op);
            let src = t.arg(o, "source", ArgT::ScoreHolder(true));
            let so = t.arg(src, "sourceObjective", ArgT::Objective);
            cond_node(t, so, ex);
        }
        let m = t.lit(to, "matches");
        let r = t.arg(m, "range", ArgT::IntRange);
        cond_node(t, r, ex);
        let d = t.lit(c, "data");
        let de = t.lit(d, "entity");
        let s = t.arg(de, "source", ArgT::Entity(true, false));
        let p = t.arg(s, "path", ArgT::NbtPath);
        cond_node(t, p, ex);
        let db = t.lit(d, "block");
        let s = t.arg(db, "sourcePos", ArgT::BlockPos);
        let p = t.arg(s, "path", ArgT::NbtPath);
        cond_node(t, p, ex);
        // ---- iscmd2 ---- data storage · blocks (all 은 끝만, masked 는 이어짐 — 정품 S11 그대로) · predicate
        let ds = t.lit(d, "storage");
        let s = t.arg(ds, "source", ArgT::Res);
        t.suggest(s, "minecraft:ask_server");
        let p = t.arg(s, "path", ArgT::NbtPath);
        cond_node(t, p, ex);
        let bl = t.lit(c, "blocks");
        let a = t.arg(bl, "start", ArgT::BlockPos);
        let b = t.arg(a, "end", ArgT::BlockPos);
        let d = t.arg(b, "destination", ArgT::BlockPos);
        let all = t.lit(d, "all");
        t.exec(all, x_cond);
        let m = t.lit(d, "masked");
        cond_node(t, m, ex);
        let pr = t.lit(c, "predicate");
        let a = t.arg(pr, "predicate", ArgT::Res);
        t.suggest(a, "minecraft:ask_server");
        cond_node(t, a, ex);
    }
    // store
    let st = t.lit(ex, "store");
    for l in ["result", "success"] {
        let r = t.lit(st, l);
        let sc = t.lit(r, "score");
        let tg = t.arg(sc, "targets", ArgT::ScoreHolder(false));
        let o = t.arg(tg, "objective", ArgT::Objective);
        t.redirect(o, ex, Some(m_store), false);
        // ---- iscmd2 ---- store … bossbar <id> (value|max)
        let bb = t.lit(r, "bossbar");
        let id = t.arg(bb, "id", ArgT::Res);
        t.suggest(id, "minecraft:ask_server");
        for l in ["value", "max"] {
            let x = t.lit(id, l);
            t.redirect(x, ex, Some(m_store), false);
        }
        for kind in ["entity", "block", "storage"] {
            let h = t.lit(r, kind);
            let tg = match kind {
                "entity" => t.arg(h, "target", ArgT::Entity(true, false)),
                "block" => t.arg(h, "targetPos", ArgT::BlockPos),
                _ => {
                    let a = t.arg(h, "target", ArgT::Res);
                    t.suggest(a, "minecraft:ask_server");
                    a
                }
            };
            let p = t.arg(tg, "path", ArgT::NbtPath);
            for ty in ["byte", "short", "int", "long", "float", "double"] {
                let y = t.lit(p, ty);
                let sc = t.arg(y, "scale", ArgT::Double(f64::MIN, f64::MAX));
                t.redirect(sc, ex, Some(m_store), false);
            }
        }
    }
}

/// wx.a addConditional: 끝이면 실행(문구), 뒤에 더 있으면 갈래(fork)로 execute 에 다시
fn cond_node(t: &mut Tree, n: usize, ex: usize) {
    t.exec(n, x_cond);
    // 정품은 같은 노드가 fork(root, …) + executes — 이어지는 낱말은 execute 의 자식으로 읽는다
    t.redirect(n, ex, Some(m_cond), true);
}

// ───────── execute 수식 ─────────

fn m_as(srv: &mut Server, ctx: &Ctx, _: &mut Out) -> Result<Vec<Src>, CmdErr> {
    Ok(ents(srv, ctx, "targets", false, false)?.into_iter().map(|t| Src { ent: Some(t), ..ctx.src.clone() }).collect())
}

pub(crate) fn rot_of(srv: &Server, t: Target) -> (f32, f32) {
    match t {
        Target::Player(i) => (srv.players[i].pitch, srv.players[i].yaw),
        Target::Mob(i) => (srv.mobs.list[i].pitch, srv.mobs.list[i].yaw),
        Target::Other(_) => (0.0, 0.0),
    }
}

fn m_at(srv: &mut Server, ctx: &Ctx, _: &mut Out) -> Result<Vec<Src>, CmdErr> {
    Ok(ents(srv, ctx, "targets", false, false)?.into_iter().map(|t| Src { pos: t.pos(srv), rot: rot_of(srv, t), ..ctx.src.clone() }).collect())
}

/// ---- iscmd2 ---- db.a(anchor, vec) facing: 출처 기준점(눈/발)에서 그 점을 보는 회전 (x 피치, y 요)
fn look_rot(from: (f64, f64, f64), to: (f64, f64, f64)) -> (f32, f32) {
    let (dx, dy, dz) = (to.0 - from.0, to.1 - from.1, to.2 - from.2);
    let h = (dx * dx + dz * dz).sqrt();
    let pitch = super::c16w_wrap((-(dy.atan2(h).to_degrees())) as f32);
    let yaw = super::c16w_wrap((dz.atan2(dx).to_degrees() as f32) - 90.0);
    (pitch, yaw)
}

fn m_facing(_: &mut Server, ctx: &Ctx, _: &mut Out) -> Result<Vec<Src>, CmdErr> {
    let to = coords(ctx, "pos").pos(&ctx.src);
    Ok(vec![Src { rot: look_rot(ctx.src.anchored_pos(), to), ..ctx.src.clone() }])
}

fn m_facing_entity(srv: &mut Server, ctx: &Ctx, _: &mut Out) -> Result<Vec<Src>, CmdErr> {
    let eyes = matches!(ctx.get("anchor"), Val::Eyes(true));
    Ok(ents(srv, ctx, "targets", false, false)?
        .into_iter()
        .map(|t| {
            let p = t.pos(srv);
            let to = if eyes { (p.0, p.1 + if matches!(t, Target::Player(_)) { 1.62 } else { 0.0 }, p.2) } else { p };
            Src { rot: look_rot(ctx.src.anchored_pos(), to), ..ctx.src.clone() }
        })
        .collect())
}

/// in <dimension>: 출처 세계 바꾸기 — isrv 출처(Src)에 차원 칸이 없다 (미확인: 지금 차원이 아니면 그 세계로 옮기지 못하고 그대로)
/// ---- rest165 ---- ze.a(execute in): di.a(ctx, "dimension") getDimension — 등록된 세계가 아니면 argument.dimension.invalid.
/// 출처의 세계만 바꾼다 (자리·회전 그대로). 그 뒤 명령은 tree::execute 가 그 차원을 끼워 돌리고, tp 는 차원을 건너 옮긴다
fn m_in(srv: &mut Server, ctx: &Ctx, _: &mut Out) -> Result<Vec<Src>, CmdErr> {
    let name = match ctx.get("dimension") {
        Val::Str(s) => s.clone(),
        _ => String::new(),
    };
    let d = match name.strip_prefix("minecraft:").unwrap_or(&name) {
        "overworld" => 0,
        "the_nether" => -1,
        "the_end" => 1,
        _ => return Err(CmdErr::new("argument.dimension.invalid", &[s(&name)])),
    };
    if !crate::dim::has_dim(srv, d) {
        return Err(CmdErr::new("argument.dimension.invalid", &[s(&name)]));
    }
    Ok(vec![Src { dim: Some(d), ..ctx.src.clone() }])
}

/// tree::execute 가 차원을 끼우지 않고 부를 명령 (스스로 차원을 건너는 것)
pub(crate) fn crosses_dim(f: super::tree::Exec) -> bool {
    f as usize == teleport as usize
}

fn m_positioned(_: &mut Server, ctx: &Ctx, _: &mut Out) -> Result<Vec<Src>, CmdErr> {
    let p = coords(ctx, "pos").pos(&ctx.src);
    Ok(vec![Src { pos: p, eyes: false, ..ctx.src.clone() }])
}

fn m_positioned_as(srv: &mut Server, ctx: &Ctx, _: &mut Out) -> Result<Vec<Src>, CmdErr> {
    Ok(ents(srv, ctx, "targets", false, false)?.into_iter().map(|t| Src { pos: t.pos(srv), ..ctx.src.clone() }).collect())
}

fn m_rotated(_: &mut Server, ctx: &Ctx, _: &mut Out) -> Result<Vec<Src>, CmdErr> {
    let Val::Rot([y, x]) = ctx.get("rot") else { return Ok(vec![]) };
    let (px, py) = ctx.src.rot;
    let f = |c: (bool, f64), base: f32| if c.0 { (base as f64 + c.1) as f32 } else { c.1 as f32 };
    Ok(vec![Src { rot: (f(*x, px), f(*y, py)), ..ctx.src.clone() }])
}

fn m_rotated_as(srv: &mut Server, ctx: &Ctx, _: &mut Out) -> Result<Vec<Src>, CmdErr> {
    Ok(ents(srv, ctx, "targets", false, false)?.into_iter().map(|t| Src { rot: rot_of(srv, t), ..ctx.src.clone() }).collect())
}

fn m_align(_: &mut Server, ctx: &Ctx, _: &mut Out) -> Result<Vec<Src>, CmdErr> {
    let Val::Swizzle(f) = ctx.get("axes") else { return Ok(vec![]) };
    let p = ctx.src.pos;
    let g = |on: bool, v: f64| if on { v.floor() } else { v };
    Ok(vec![Src { pos: (g(f[0], p.0), g(f[1], p.1), g(f[2], p.2)), ..ctx.src.clone() }])
}

fn m_anchored(_: &mut Server, ctx: &Ctx, _: &mut Out) -> Result<Vec<Src>, CmdErr> {
    let Val::Eyes(e) = ctx.get("anchor") else { return Ok(vec![]) };
    Ok(vec![Src { eyes: *e, ..ctx.src.clone() }])
}

/// ScoreHolderArgument.getNames — 이름들 (선택자면 플레이어 이름·엔티티 UUID)
pub(crate) fn holders(srv: &Server, ctx: &Ctx, name: &str, wildcard: bool) -> Result<Vec<String>, CmdErr> {
    match ctx.get(name) {
        Val::Holder(Some(sel), _) => {
            if sel.uses_selector && ctx.src.perm < 2 {
                return Err(CmdErr::new("argument.entity.selector.not_allowed", &[]));
            }
            let v: Vec<String> = sel.find(srv, &ctx.src).into_iter().map(|t| who(srv, t)).collect();
            if v.is_empty() {
                return Err(CmdErr::new("argument.scoreHolder.empty", &[]));
            }
            Ok(v)
        }
        Val::Holder(None, n) if n == "*" => {
            let v = srv.scoreboard.players();
            if v.is_empty() && !wildcard {
                return Err(CmdErr::new("argument.scoreHolder.empty", &[]));
            }
            Ok(v)
        }
        Val::Holder(None, n) => Ok(vec![n.clone()]),
        _ => Ok(vec![]),
    }
}

pub(crate) fn holder1(srv: &Server, ctx: &Ctx, name: &str) -> Result<String, CmdErr> {
    let v = holders(srv, ctx, name, false)?;
    if v.len() > 1 {
        return Err(CmdErr::new("argument.entity.toomany", &[]));
    }
    Ok(v.into_iter().next().unwrap_or_default())
}

pub(crate) fn objective(srv: &Server, ctx: &Ctx, name: &str, writable: bool) -> Result<String, CmdErr> {
    let o = ctx.get(name).str().to_string();
    if srv.scoreboard.objective(&o).is_none() {
        return Err(CmdErr::new("arguments.objective.notFound", &[s(&o)]));
    }
    if writable && srv.scoreboard.read_only(&o) {
        return Err(CmdErr::new("arguments.objective.readonly", &[s(&o)]));
    }
    Ok(o)
}

/// BlockPosArgument.getLoadedBlockPos: 청크가 없으면(높이 밖 포함) argument.pos.unloaded
pub(crate) fn loaded(srv: &Server, ctx: &Ctx, name: &str) -> Result<(i32, i32, i32), CmdErr> {
    let (x, y, z) = coords(ctx, name).block(&ctx.src);
    if !in_world(y) || !srv.world.is_loaded(x >> 4, z >> 4) {
        return Err(CmdErr::new("argument.pos.unloaded", &[]));
    }
    Ok((x, y, z))
}

pub(crate) fn data_holder(srv: &Server, ctx: &Ctx, ent: &str, pos: &str) -> Result<Holder, CmdErr> {
    // ---- iscmd2 ---- storage <target:resource_location> 는 같은 이름 "target"/"source" 의 글자 값
    if let Val::Str(id) = ctx.get(ent) {
        return Ok(Holder::Storage(id.clone()));
    }
    if ctx.has(ent) {
        Ok(Holder::Entity(one(srv, ctx, ent)?))
    } else {
        let (x, y, z) = loaded(srv, ctx, pos)?;
        Ok(Holder::Block(x, y, z))
    }
}

fn m_store(srv: &mut Server, ctx: &Ctx, _: &mut Out) -> Result<Vec<Src>, CmdErr> {
    let result = has_lit(ctx, "result");
    let st = if has_lit(ctx, "bossbar") {
        Store::Boss(ctx.get("id").str().to_string(), has_lit(ctx, "max"), result)
    } else if has_lit(ctx, "score") {
        let names = holders(srv, ctx, "targets", true)?;
        let o = objective(srv, ctx, "objective", true)?;
        Store::Score(names, o, result)
    } else {
        let h = data_holder(srv, ctx, "target", "targetPos")?;
        let Val::Path(p) = ctx.get("path") else { return Ok(vec![]) };
        let ty = ["byte", "short", "int", "long", "float", "double"].into_iter().find(|t| has_lit(ctx, t)).unwrap_or("double");
        let sc = match ctx.get("scale") {
            Val::Double(v) => *v,
            _ => 1.0,
        };
        Store::Data(h, p.clone(), ty, sc, result)
    };
    let mut src = ctx.src.clone();
    src.stores.push(st);
    Ok(vec![src])
}

/// (세는 꼴?, 값) — 세는 꼴이면 값=개수, 아니면 0/1
fn cond(srv: &Server, ctx: &Ctx) -> Result<(bool, i32), CmdErr> {
    // ---- iscmd2 ---- wx blocks: 칸마다 상태·타일 NBT(x·y·z 빼고) 같은지, masked 는 원본 공기 건너뜀 — 다 같으면 센 수, 하나라도 다르면 0
    if ctx.has("start") && ctx.has("destination") {
        let a = coords(ctx, "start").block(&ctx.src);
        let b = coords(ctx, "end").block(&ctx.src);
        let d = coords(ctx, "destination").block(&ctx.src);
        let lo = (a.0.min(b.0), a.1.min(b.1), a.2.min(b.2));
        let hi = (a.0.max(b.0), a.1.max(b.1), a.2.max(b.2));
        let vol = (hi.0 - lo.0 + 1) as i64 * (hi.1 - lo.1 + 1) as i64 * (hi.2 - lo.2 + 1) as i64;
        if vol > 32768 {
            return Err(CmdErr::new("commands.execute.blocks.toobig", &[s(32768), s(vol)]));
        }
        let ld = |p: (i32, i32, i32)| in_world(p.1) && srv.world.is_loaded(p.0 >> 4, p.2 >> 4);
        let dhi = (d.0 + hi.0 - lo.0, d.1 + hi.1 - lo.1, d.2 + hi.2 - lo.2);
        if !ld(lo) || !ld(hi) || !ld(d) || !ld(dhi) {
            return Err(CmdErr::new("argument.pos.unloaded", &[]));
        }
        let masked = has_lit(ctx, "masked");
        let strip = |c: Option<Compound>| {
            c.map(|mut c| {
                for k in ["x", "y", "z"] {
                    c.remove(k);
                }
                c
            })
        };
        let mut n = 0;
        for z in lo.2..=hi.2 {
            for y in lo.1..=hi.1 {
                for x in lo.0..=hi.0 {
                    let (tx, ty, tz) = (d.0 + x - lo.0, d.1 + y - lo.1, d.2 + z - lo.2);
                    let st = srv.world.get(x, y, z);
                    if masked && st >> 4 == 0 {
                        continue;
                    }
                    if st != srv.world.get(tx, ty, tz) || strip(crate::tile::get_nbt(srv, x, y, z)) != strip(crate::tile::get_nbt(srv, tx, ty, tz)) {
                        return Ok((true, 0));
                    }
                    n += 1;
                }
            }
        }
        return Ok((true, n));
    }
    // ---- iscmd2 ---- predicate <id>: 켠 데이터팩 predicates (없으면 arguments… 정품 cv unknown — 미확인: 실행 문맥 엔티티·위치 조건)
    if ctx.has("predicate") {
        let id = ctx.get("predicate").str().to_string();
        let Some(act) = crate::datapack::active() else { return Err(CmdErr::new("arguments.predicate.unknown", &[s(&id)])) };
        let Some(c) = act.preds.map.get(&id).cloned() else { return Err(CmdErr::new("arguments.predicate.unknown", &[s(&id)])) };
        let pctx = crate::datapack::pred::Ctx { this_kind: ctx.src.ent.map(|e| super::sel::type16(srv, e)), ..Default::default() };
        let mut r = crate::jrand::JRandom::new(crate::level::now_ms());
        return Ok((false, crate::datapack::pred::test(&c, &pctx, &mut r, &act, 0) as i32));
    }
    if ctx.has("entities") {
        return Ok((true, ents(srv, ctx, "entities", false, false)?.len() as i32));
    }
    if ctx.has("path") && (ctx.has("source") || ctx.has("sourcePos")) {
        let h = data_holder(srv, ctx, "source", "sourcePos")?;
        let Val::Path(p) = ctx.get("path") else { return Ok((true, 0)) };
        let root = Tag::Compound(h.get(srv)?);
        return Ok((true, p.get(&root).map_or(0, |v| v.len() as i32)));
    }
    if matches!(ctx.get("block"), Val::BlockPred(..) | Val::BlockTag(..)) {
        let (x, y, z) = loaded(srv, ctx, "pos")?;
        let p = block_pred(ctx.get("block"))?;
        return Ok((false, p.test(srv, x, y, z) as i32));
    }
    // score
    let target = holder1(srv, ctx, "target")?;
    let to = objective(srv, ctx, "targetObjective", false)?;
    let Some(a) = srv.scoreboard.score(&target, &to).map(|s| s.value) else { return Ok((false, 0)) };
    if let Val::IRange(r) = ctx.get("range") {
        return Ok((false, r.matches(a) as i32));
    }
    let source = holder1(srv, ctx, "source")?;
    let so = objective(srv, ctx, "sourceObjective", false)?;
    let Some(b) = srv.scoreboard.score(&source, &so).map(|s| s.value) else { return Ok((false, 0)) };
    let r = if has_lit(ctx, "<") {
        a < b
    } else if has_lit(ctx, "<=") {
        a <= b
    } else if has_lit(ctx, "=") {
        a == b
    } else if has_lit(ctx, ">") {
        a > b
    } else {
        a >= b
    };
    Ok((false, r as i32))
}

/// ---- isdpack2 ---- 블록 맞춤 (eg.a 블록 / eg.c 태그). 태그는 실행 때 켠 데이터팩에서 찾는다 (eg: 없으면 arguments.block.tag.unknown)
pub enum BlockPredT<'a> {
    Block(usize, &'a [(usize, usize)], &'a Option<Compound>),
    Tag(Vec<String>, &'a [(String, String)], &'a Option<Compound>),
}

pub fn block_pred(v: &Val) -> Result<BlockPredT<'_>, CmdErr> {
    match v {
        Val::BlockPred(bi, props, nbt) => Ok(BlockPredT::Block(*bi, props, nbt)),
        Val::BlockTag(id, props, nbt) => {
            let list = crate::datapack::active().and_then(|a| a.tags.get("blocks", id).map(|v| v.to_vec()));
            let Some(list) = list else { return Err(CmdErr::new("arguments.block.tag.unknown", &[s(id)])) };
            Ok(BlockPredT::Tag(list, props, nbt))
        }
        _ => Err(CmdErr::new("arguments.block.tag.unknown", &[s("")])),
    }
}

impl BlockPredT<'_> {
    /// 1.8 본문 상태 하나가 맞나 (nbt 는 보지 않음)
    pub fn test_raw(&self, have: u16) -> bool {
        let t = table();
        match self {
            BlockPredT::Block(bi, props, _) => {
                let b = &t.blocks[*bi];
                // 지정 속성을 다 맞춘 1.16 상태들 중 하나라도 옛 값이 같으면
                let n: usize = b.props.iter().map(|(_, v)| v.len()).product::<usize>().max(1);
                (0..n as u32).any(|i| {
                    let st = b.first + i;
                    let ok_props = t.decode(st).is_some_and(|(_, vals)| props.iter().all(|(p, v)| vals[*p] == *v));
                    ok_props && t.raw.get(st as usize) == Some(&have)
                })
            }
            BlockPredT::Tag(list, props, _) => {
                // eg.c: 태그에 든 블록이고, 글자 속성마다 그 블록에 그 이름 속성이 있고 값이 읽히고 같아야
                let Some(name) = crate::datapack::tags::block_name16(have) else { return false };
                if !list.iter().any(|x| x == name) {
                    return false;
                }
                if props.is_empty() {
                    return true;
                }
                let Some((b, vals)) = t.decode(crate::v1165::tables::state16(have)) else { return false };
                props.iter().all(|(k, v)| {
                    let Some(pi) = b.props.iter().position(|(n, _)| n == k) else { return false };
                    let Some(vi) = b.props[pi].1.iter().position(|x| x == v) else { return false };
                    vals[pi] == vi
                })
            }
        }
    }
    fn nbt(&self) -> &Option<Compound> {
        match self {
            BlockPredT::Block(_, _, n) | BlockPredT::Tag(_, _, n) => n,
        }
    }
    pub fn test(&self, srv: &Server, x: i32, y: i32, z: i32) -> bool {
        self.test_raw(srv.world.get(x, y, z))
            && self.nbt().as_ref().is_none_or(|want| {
                crate::tile::get_nbt(srv, x, y, z).is_some_and(|have| nbt_compare(&Tag::Compound(want.clone()), &Tag::Compound(have), true))
            })
    }
}

fn m_cond(srv: &mut Server, ctx: &Ctx, _: &mut Out) -> Result<Vec<Src>, CmdErr> {
    let want = !has_lit(ctx, "unless");
    let (_, v) = cond(srv, ctx)?;
    Ok(if want == (v > 0) { vec![ctx.src.clone()] } else { vec![] })
}

fn x_cond(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let want = !has_lit(ctx, "unless");
    let (count, v) = cond(srv, ctx)?;
    if count {
        // wx.a(boolean, CommandNumericPredicate)
        if want {
            if v > 0 {
                ok(out, &ctx.src, tr("commands.execute.conditional.pass_count", &[s(v)]), false);
                return Ok(v);
            }
            return Err(CmdErr::new("commands.execute.conditional.fail", &[]));
        }
        if v == 0 {
            ok(out, &ctx.src, tr("commands.execute.conditional.pass", &[]), false);
            return Ok(1);
        }
        return Err(CmdErr::new("commands.execute.conditional.fail_count", &[s(v)]));
    }
    if want == (v > 0) {
        ok(out, &ctx.src, tr("commands.execute.conditional.pass", &[]), false);
        Ok(1)
    } else {
        Err(CmdErr::new("commands.execute.conditional.fail", &[]))
    }
}

// ───────── 명령 몸통 ─────────

/// xh.a: entity.kill() 마다, 하나면 이름 / 여럿이면 수
fn kill(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let list = if ctx.has("targets") { ents(srv, ctx, "targets", true, false)? } else { vec![entity_src(ctx)?] };
    let first = name_comp(srv, list[0]);
    let names: Vec<String> = list.iter().map(|&t| who(srv, t)).collect();
    for n in &names {
        legacy(srv, &ctx.src, &format!("kill {n}"));
    }
    let c = if list.len() == 1 { tr("commands.kill.success.single", &[first]) } else { tr("commands.kill.success.multiple", &[s(list.len())]) };
    ok(out, &ctx.src, c, true);
    Ok(list.len() as i32)
}

/// dw.a.a(db, boolean) toComponent — 메시지 글의 선택자를 이름 성분으로 (권한 2 미만이면 글 그대로)
pub(crate) fn message_comp(srv: &Server, ctx: &Ctx, name: &str) -> Value {
    let Val::Message(text, sels) = ctx.get(name) else { return json!({"text": ""}) };
    if sels.is_empty() || ctx.src.perm < 2 {
        return json!({"text": text});
    }
    let chars: Vec<char> = text.chars().collect();
    let mut extra = Vec::new();
    let mut at = 0;
    for (a, b, sel) in sels {
        extra.push(json!({"text": chars[at..*a].iter().collect::<String>()}));
        let names: Vec<Value> = sel.find(srv, &ctx.src).into_iter().map(|t| name_comp(srv, t)).collect();
        extra.push(format_list(names));
        at = *b;
    }
    let head = extra.remove(0);
    let mut c = head;
    if at < chars.len() {
        extra.push(json!({"text": chars[at..].iter().collect::<String>()}));
    }
    if !extra.is_empty() {
        c["extra"] = Value::Array(extra);
    }
    c
}

/// yk: chat.type.announcement [보낸 이, 메시지 성분]
fn say(srv: &mut Server, ctx: &Ctx, _: &mut Out) -> R {
    let Val::Message(text, _) = ctx.get("message") else { return Ok(0) };
    let msg = message_comp(srv, ctx, "message");
    let who = super::src_name(srv, &ctx.src);
    let plain = text.clone();
    eprintln!("[isrv] [{}] {plain}", who["text"].as_str().unwrap_or("?"));
    srv.chat_all_json(&json!({"translate": "chat.type.announcement", "with": [who, msg]}).to_string());
    Ok(1)
}

fn tag_mod(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let list = ents(srv, ctx, "targets", true, false)?;
    let name = ctx.get("name").str().to_string();
    let add = has_lit(ctx, "add");
    let mut n = 0;
    for &t in &list {
        let done = if add { crate::tags::add13(srv, t, &name) } else { crate::tags::remove(srv, t, &name) };
        n += done as i32;
    }
    if n == 0 {
        return Err(CmdErr::new(if add { "commands.tag.add.failed" } else { "commands.tag.remove.failed" }, &[]));
    }
    let v = if add { "add" } else { "remove" };
    let c = if list.len() == 1 {
        tr(&format!("commands.tag.{v}.success.single"), &[s(&name), name_comp(srv, list[0])])
    } else {
        tr(&format!("commands.tag.{v}.success.multiple"), &[s(&name), s(list.len())])
    };
    ok(out, &ctx.src, c, true);
    Ok(n)
}

fn tag_list(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let list = ents(srv, ctx, "targets", true, false)?;
    // HashSet<String> 에 모으기 (정품 순서 = 해시 칸 순서)
    let mut all: Vec<String> = Vec::new();
    for &t in &list {
        for g in crate::tags::get(srv, t) {
            if !all.contains(&g) {
                all.push(g);
            }
        }
    }
    crate::tags::hashset_order(&mut all);
    let joined = format_list(all.iter().map(|g| json!({"text": g, "color": "green"})).collect());
    let c = if list.len() == 1 {
        let who = name_comp(srv, list[0]);
        if all.is_empty() {
            tr("commands.tag.list.single.empty", &[who])
        } else {
            tr("commands.tag.list.single.success", &[who, s(all.len()), joined])
        }
    } else if all.is_empty() {
        tr("commands.tag.list.multiple.empty", &[s(list.len())])
    } else {
        tr("commands.tag.list.multiple.success", &[s(list.len()), s(all.len()), joined])
    };
    ok(out, &ctx.src, c, false);
    Ok(all.len() as i32)
}

/// 1.16.5 GameRules (brt) 등록 순서와 기본값
pub const RULES: &[(&str, &str)] = &[
    ("doFireTick", "true"),
    ("mobGriefing", "true"),
    ("keepInventory", "false"),
    ("doMobSpawning", "true"),
    ("doMobLoot", "true"),
    ("doTileDrops", "true"),
    ("doEntityDrops", "true"),
    ("commandBlockOutput", "true"),
    ("naturalRegeneration", "true"),
    ("doDaylightCycle", "true"),
    ("logAdminCommands", "true"),
    ("showDeathMessages", "true"),
    ("randomTickSpeed", "3"),
    ("sendCommandFeedback", "true"),
    ("reducedDebugInfo", "false"),
    ("spectatorsGenerateChunks", "true"),
    ("spawnRadius", "10"),
    ("disableElytraMovementCheck", "false"),
    ("maxEntityCramming", "24"),
    ("doWeatherCycle", "true"),
    ("doLimitedCrafting", "false"),
    ("maxCommandChainLength", "65536"),
    ("announceAdvancements", "true"),
    ("disableRaids", "false"),
    ("doInsomnia", "true"),
    ("doImmediateRespawn", "false"),
    ("drowningDamage", "true"),
    ("fallDamage", "true"),
    ("fireDamage", "true"),
    ("doPatrolSpawning", "true"),
    ("doTraderSpawning", "true"),
    ("forgiveDeadPlayers", "true"),
    ("universalAnger", "false"),
];

fn rule_value(srv: &Server, name: &str) -> String {
    let def = RULES.iter().find(|(n, _)| *n == name).map(|(_, d)| *d).unwrap_or("");
    let v = srv.level.rule(name);
    if v.is_empty() {
        return def.to_string();
    }
    // 정수 규칙: 정품 IntegerValue.deserialize — 못 읽으면 그대로 (미확인)
    v
}

fn gamerule(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let t = tree();
    let name = ctx.nodes.iter().rev().find_map(|&n| match t.nodes[n].kind {
        super::tree::Kind::Lit(l) if RULES.iter().any(|(r, _)| *r == l) => Some(l),
        _ => None,
    });
    let Some(name) = name else { return Ok(0) };
    let res = |v: &str| -> i32 {
        match v {
            "true" => 1,
            "false" => 0,
            n => n.parse().unwrap_or(0),
        }
    };
    if ctx.has("value") {
        let v = match ctx.get("value") {
            Val::Bool(b) => b.to_string(),
            Val::Int(i) => i.to_string(),
            _ => return Ok(0),
        };
        legacy(srv, &ctx.src, &format!("gamerule {name} {v}"));
        ok(out, &ctx.src, tr("commands.gamerule.set", &[s(name), s(&v)]), true);
        return Ok(res(&v));
    }
    let v = rule_value(srv, name);
    ok(out, &ctx.src, tr("commands.gamerule.query", &[s(name), s(&v)]), false);
    Ok(res(&v))
}

fn day(srv: &Server) -> i32 {
    (srv.level.day_time() % 24000) as i32
}

fn time_set(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let v = if ctx.has("time") {
        ctx.get("time").int()
    } else {
        [("day", 1000), ("noon", 6000), ("night", 13000), ("midnight", 18000)].into_iter().find(|(l, _)| has_lit(ctx, l)).map_or(0, |(_, v)| v)
    };
    legacy(srv, &ctx.src, &format!("time set {v}"));
    let d = day(srv);
    ok(out, &ctx.src, tr("commands.time.set", &[s(v)]), true);
    Ok(d)
}

fn time_add(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let v = ctx.get("time").int();
    legacy(srv, &ctx.src, &format!("time add {v}"));
    let d = day(srv);
    ok(out, &ctx.src, tr("commands.time.set", &[s(d)]), true);
    Ok(d)
}

fn time_query(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let v = if has_lit(ctx, "daytime") {
        day(srv)
    } else if has_lit(ctx, "gametime") {
        (srv.level.time() % i32::MAX as i64) as i32
    } else {
        (srv.level.day_time() / 24000 % i32::MAX as i64) as i32
    };
    ok(out, &ctx.src, tr("commands.time.query", &[s(v)]), false);
    Ok(v)
}

fn weather(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let ticks = if ctx.has("duration") { ctx.get("duration").int() * 20 } else { 6000 };
    let kind = ["clear", "rain", "thunder"].into_iter().find(|l| has_lit(ctx, l)).unwrap_or("clear");
    legacy(srv, &ctx.src, &format!("weather {kind} {}", ticks / 20));
    ok(out, &ctx.src, tr(&format!("commands.weather.set.{kind}"), &[]), true);
    Ok(ticks)
}

fn gamemode(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let (mode, id) = [("survival", 0), ("creative", 1), ("adventure", 2), ("spectator", 3)].into_iter().find(|(l, _)| has_lit(ctx, l)).unwrap_or(("survival", 0));
    let list = if ctx.has("target") {
        ents(srv, ctx, "target", true, true)?
    } else {
        match ctx.src.ent {
            Some(t @ Target::Player(_)) => vec![t],
            _ => return Err(CmdErr::new("permissions.requires.player", &[])),
        }
    };
    let comp = tr(&format!("gameMode.{mode}"), &[]);
    let mut n = 0;
    for t in list {
        let Target::Player(i) = t else { continue };
        if srv.players[i].mode == id {
            continue;
        }
        // xc.a logGamemodeChange: 자기면 success.self, 남이면 (sendCommandFeedback 이면) 그 사람에게 gameMode.changed + success.other
        srv.set_mode(i, id);
        srv.players[i].fall = 0.0;
        if ctx.src.ent == Some(t) {
            ok(out, &ctx.src, tr("commands.gamemode.success.self", &[comp.clone()]), true);
        } else {
            if srv.level.rule_bool("sendCommandFeedback") {
                crate::cmd::send_json(srv, i, &tr("gameMode.changed", &[comp.clone()]).to_string());
            }
            ok(out, &ctx.src, tr("commands.gamemode.success.other", &[name_comp(srv, t), comp.clone()]), true);
        }
        n += 1;
    }
    Ok(n)
}

/// 1.16 효과 번호 (등록 순서 +1). 옛 서버에 없는 번호(1.13+ 효과)는 None
fn effect_id(name: &str) -> Option<i32> {
    let id = table().effects.iter().position(|e| e == name)? as i32 + 1;
    // ---- iscmd2 ---- 1.16 서버는 28~32 까지 (cmd_item::EFFECTS_116)
    let max = if crate::ver::current() >= crate::ver::SrvVer::V1_16_5 {
        32
    } else if crate::ver::current() >= crate::ver::SrvVer::V1_12_2 {
        27
    } else {
        23
    };
    (id <= max).then_some(id)
}

const INSTANT: &[&str] = &["minecraft:instant_health", "minecraft:instant_damage", "minecraft:saturation"];

pub(crate) fn living(srv: &Server, t: Target) -> bool {
    !matches!(t, Target::Other(_)) || srv.dims.here.stands.iter().any(|s| s.eid == t.eid(srv))
}

fn effect_give(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let list = ents(srv, ctx, "targets", true, false)?;
    let e = ctx.get("effect").str().to_string();
    let instant = INSTANT.contains(&e.as_str());
    let ticks = if ctx.has("seconds") {
        let sec = ctx.get("seconds").int();
        if instant { sec } else { sec * 20 }
    } else if instant {
        1
    } else {
        600
    };
    let amp = if ctx.has("amplifier") { ctx.get("amplifier").int() } else { 0 };
    let hide = matches!(ctx.get("hideParticles"), Val::Bool(true));
    let mut n = 0;
    for &t in &list {
        if !living(srv, t) {
            continue;
        }
        let Some(id) = effect_id(&e) else { continue };
        let line = format!("effect {} {id} {} {amp} {hide}", who(srv, t), (ticks / 20).max(1));
        if legacy(srv, &ctx.src, &line).0 {
            n += 1;
        }
    }
    if n == 0 {
        return Err(CmdErr::new("commands.effect.give.failed", &[]));
    }
    let ec = tr(&format!("effect.{}", e.replacen(':', ".", 1)), &[]);
    // wu: 정품은 자리 둘인 문구에 초(ticks/20)를 셋째 인자로 더 넘긴다 (정품 1.16.5 서버 대조)
    let sec = s(ticks / 20);
    let c = if list.len() == 1 { tr("commands.effect.give.success.single", &[ec, name_comp(srv, list[0]), sec]) } else { tr("commands.effect.give.success.multiple", &[ec, s(list.len()), sec]) };
    ok(out, &ctx.src, c, true);
    Ok(n)
}

fn effect_clear(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let list = if ctx.has("targets") { ents(srv, ctx, "targets", true, false)? } else { vec![entity_src(ctx)?] };
    let specific = ctx.has("effect");
    let e = ctx.get("effect").str().to_string();
    let mut n = 0;
    for &t in &list {
        if !living(srv, t) {
            continue;
        }
        let line = if specific {
            let Some(id) = effect_id(&e) else { continue };
            format!("effect {} {id} 0", who(srv, t))
        } else {
            format!("effect {} clear", who(srv, t))
        };
        if legacy(srv, &ctx.src, &line).0 {
            n += 1;
        }
    }
    if n == 0 {
        return Err(CmdErr::new(if specific { "commands.effect.clear.specific.failed" } else { "commands.effect.clear.everything.failed" }, &[]));
    }
    let c = if specific {
        let ec = tr(&format!("effect.{}", e.replacen(':', ".", 1)), &[]);
        if list.len() == 1 {
            tr("commands.effect.clear.specific.success.single", &[ec, name_comp(srv, list[0])])
        } else {
            tr("commands.effect.clear.specific.success.multiple", &[ec, s(list.len())])
        }
    } else if list.len() == 1 {
        tr("commands.effect.clear.everything.success.single", &[name_comp(srv, list[0])])
    } else {
        tr("commands.effect.clear.everything.success.multiple", &[s(list.len())])
    };
    ok(out, &ctx.src, c, true);
    Ok(n)
}

/// ItemStack.getDisplayName (bmb): chat.square_brackets [이름] + 흔함(흰색) + show_item. 희귀도 색은 미확인(늘 흰색)
pub(crate) fn item_comp(name: &str, count: i32, nbt: &Option<Compound>) -> Value {
    let path = name.strip_prefix("minecraft:").unwrap_or(name);
    let is_block = table().block(name).is_some();
    let hover = json!({"translate": format!("{}.minecraft.{path}", if is_block { "block" } else { "item" })});
    let mut contents = json!({"id": name});
    if count != 1 {
        contents["count"] = json!(count);
    }
    if let Some(c) = nbt {
        contents["tag"] = json!(super::snbt::to_string(&Tag::Compound(c.clone())));
    }
    json!({"translate": "chat.square_brackets", "with": [{"text": "", "extra": [hover]}], "color": "white", "hoverEvent": {"action": "show_item", "contents": contents}})
}

/// ---- bug1165 ---- 1.16.5 서버면 명령의 아이템 {…} (1.16 꼴) → 서버 안 꼴 (v1165::item::tag16_in, 와이어 read16 과 같은 변환). 그 밖 버전은 그대로
pub(crate) fn tag_in(name: &str, nbt: &Option<Compound>) -> (Option<Compound>, Option<i16>) {
    let Some(c) = nbt.clone().filter(|_| crate::flat::on()) else { return (nbt.clone(), None) };
    let id = table().items.iter().find(|(n, ..)| *n == name).map(|x| x.1 as i16).or_else(|| crate::block::item_by_name(name).map(|r| r.id as i16));
    let Some(id) = id else { return (Some(c), None) };
    let mut c = c;
    let d = crate::v1165::item::tag16_in(id, &mut c);
    ((!c.0.is_empty()).then_some(c), d)
}

fn give(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let list = ents(srv, ctx, "targets", true, true)?;
    let Val::Item(name, nbt16) = ctx.get("item").clone() else { return Ok(0) };
    let count = if ctx.has("count") { ctx.get("count").int() } else { 1 };
    // ---- bug1165 ---- 1.16.5: {…} 은 1.16 꼴 (Enchantments·Damage) — 서버 안 꼴(ench·손상값)로 (정품 ey.a → bmb.setTag 는 그 꼴 그대로 읽는다)
    let (nbt, dmg) = tag_in(&name, &nbt16);
    // ---- content1165 ---- 모드 v5 아이템: 옛 give 에 이름 그대로 (손상값 0)
    if !name.starts_with("minecraft:") && crate::block::item_by_name(&name).is_some() {
        for &t in &list {
            legacy(srv, &ctx.src, format!("give {} {name} {count} 0 {}", who(srv, t), snbt_legacy(&nbt)).trim_end());
        }
        let ic = item_comp(&name, count, &nbt);
        let c = if list.len() == 1 { tr("commands.give.success.single", &[s(count), ic, name_comp(srv, list[0])]) } else { tr("commands.give.success.multiple", &[s(count), ic, s(list.len())]) };
        ok(out, &ctx.src, c, true);
        return Ok(list.len() as i32);
    }
    // ---- fin1165 ---- 1.16.5 모드: 정품 Registry.ITEM 이름 → 서버 아이템 짝(item12) 먼저 (1.13 표는 quartz_block→조각된·pumpkin→조각한 호박처럼
    // 1.12 번호 하나에 이름 둘이 걸린 것을 틀리게 준다 · oak_wood 는 아예 없음)
    if let Some((id, meta)) = crate::flat::on().then(|| crate::v1165::tables::item12_named(&name)).flatten() {
        for &t in &list {
            legacy(srv, &ctx.src, format!("give {} {} {count} {} {}", who(srv, t), iname(id as i32), dmg.unwrap_or(meta), snbt_legacy(&nbt)).trim_end());
        }
        let ic = item_comp(&name, count, &nbt16);
        let c = if list.len() == 1 { tr("commands.give.success.single", &[s(count), ic, name_comp(srv, list[0])]) } else { tr("commands.give.success.multiple", &[s(count), ic, s(list.len())]) };
        ok(out, &ctx.src, c, true);
        return Ok(list.len() as i32);
    }
    let Some(&(_, id, meta)) = table().items.iter().find(|(n, ..)| *n == name).map(|x| x) else {
        // ---- bug1165 ---- 1.16.5 모드의 1.14~1.16 새 아이템: 옛 give 가 이름으로 확장 아이템을 찾는다 (block::item_by_name → flat)
        if crate::flat::on() && crate::flat::item_named(&name).is_some() {
            for &t in &list {
                legacy(srv, &ctx.src, format!("give {} {name} {count} {} {}", who(srv, t), dmg.unwrap_or(0), snbt_legacy(&nbt)).trim_end());
            }
            let ic = item_comp(&name, count, &nbt16);
            let c = if list.len() == 1 { tr("commands.give.success.single", &[s(count), ic, name_comp(srv, list[0])]) } else { tr("commands.give.success.multiple", &[s(count), ic, s(list.len())]) };
            ok(out, &ctx.src, c, true);
            return Ok(list.len() as i32);
        }
        return Err(CmdErr::new("argument.item.id.invalid", &[s(&name)]));
    };
    for &t in &list {
        legacy(srv, &ctx.src, &format!("give {} {} {count} {} {}", who(srv, t), iname(id), dmg.unwrap_or(meta as i16), snbt_legacy(&nbt)).trim_end().to_string());
    }
    let ic = item_comp(&name, count, &nbt16);
    let c = if list.len() == 1 { tr("commands.give.success.single", &[s(count), ic, name_comp(srv, list[0])]) } else { tr("commands.give.success.multiple", &[s(count), ic, s(list.len())]) };
    ok(out, &ctx.src, c, true);
    Ok(list.len() as i32)
}

pub(crate) fn in_world(y: i32) -> bool {
    (0..256).contains(&y)
}

fn setblock(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let (x, y, z) = loaded(srv, ctx, "pos")?;
    let Val::Block(state, nbt) = ctx.get("block").clone() else { return Ok(0) };
    let mode = ["destroy", "keep"].into_iter().find(|l| has_lit(ctx, l)).unwrap_or("replace");
    // ---- raid1165 ---- 1.16.5 서버: 확장 블록(종·벌집·…)은 옛 명령이 이름을 몰라 바로 놓는다 (ya SetBlockCommand: keep 은 공기일 때만 ·
    // destroy 는 부수고 · 같은 상태면 실패). 블록 엔티티 NBT 는 미확인 (안 씀)
    if crate::flat::on() && legacy_block(state).is_none() {
        // ---- content1165 ---- 모드 v5 블록 (args block_any 가 v5map 상태로 실은 것) 도 확장 블록과 같은 길로 바로 놓는다
        let raw = crate::v1165::v5map::state_up(state).unwrap_or_else(|| crate::flat::up(state));
        if raw < crate::flat::EXT_RAW_FIRST && crate::v1165::v5map::state_up(state).is_none() {
            return Err(CmdErr::new("commands.setblock.failed", &[]));
        }
        let old = srv.world.get(x, y, z);
        if (mode == "keep" && old >> 4 != 0) || old == raw {
            return Err(CmdErr::new("commands.setblock.failed", &[]));
        }
        if mode == "destroy" && old >> 4 != 0 {
            crate::tick::break_block(srv, x, y, z, None, true);
        }
        // ---- blk1165 ---- ef BlockInput.place: updateFromNeighbourShapes (대나무·덩굴 → 1틱 예약)
        let (raw, sched) = crate::flat::survive16::setblock(srv, (x, y, z), raw);
        crate::tick::set_block(srv, x, y, z, raw);
        if sched {
            crate::tick::schedule(srv, x, y, z, raw >> 4, 1);
        }
        ok(out, &ctx.src, tr("commands.setblock.success", &[s(x), s(y), s(z)]), true);
        return Ok(1);
    }
    let Some((id, meta)) = legacy_block(state) else { return Err(CmdErr::new("commands.setblock.failed", &[])) };
    let line = format!("setblock {x} {y} {z} {} {meta} {mode} {}", bname(id), snbt_legacy(&nbt));
    if !legacy(srv, &ctx.src, line.trim_end()).0 {
        return Err(CmdErr::new("commands.setblock.failed", &[]));
    }
    ok(out, &ctx.src, tr("commands.setblock.success", &[s(x), s(y), s(z)]), true);
    Ok(1)
}

fn fill(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let a = loaded(srv, ctx, "from")?;
    let b = loaded(srv, ctx, "to")?;
    let vol = ((a.0 - b.0).abs() as i64 + 1) * ((a.1 - b.1).abs() as i64 + 1) * ((a.2 - b.2).abs() as i64 + 1);
    if vol > 32768 {
        return Err(CmdErr::new("commands.fill.toobig", &[s(32768), s(vol)]));
    }
    let Val::Block(state, nbt) = ctx.get("block").clone() else { return Ok(0) };
    let Some((id, meta)) = legacy_block(state) else { return Err(CmdErr::new("commands.fill.failed", &[])) };
    let mut mode = ["keep", "outline", "hollow", "destroy"].into_iter().find(|l| has_lit(ctx, l)).unwrap_or("replace").to_string();
    // ---- isdpack2 ---- 태그 맞춤·속성 일부만 정한 맞춤: 칸마다 맞춰 보고 옛 setblock 으로 (wz: BlockPos.betweenClosed 차례 — x 가 가장 빨리)
    let partial = matches!(ctx.get("filter"), Val::BlockPred(bi, props, _) if props.len() != table().blocks[*bi].props.len());
    if matches!(ctx.get("filter"), Val::BlockTag(..)) || partial {
        let p = block_pred(ctx.get("filter"))?;
        let (lo, hi) = ((a.0.min(b.0), a.1.min(b.1), a.2.min(b.2)), (a.0.max(b.0), a.1.max(b.1), a.2.max(b.2)));
        let mut n = 0;
        let tail = snbt_legacy(&nbt);
        for z in lo.2..=hi.2 {
            for y in lo.1..=hi.1 {
                for x in lo.0..=hi.0 {
                    if !p.test(srv, x, y, z) {
                        continue;
                    }
                    let line = format!("setblock {x} {y} {z} {} {meta} replace {tail}", bname(id));
                    if legacy(srv, &ctx.src, line.trim_end()).0 {
                        n += 1;
                    }
                }
            }
        }
        if n == 0 {
            return Err(CmdErr::new("commands.fill.failed", &[]));
        }
        ok(out, &ctx.src, tr("commands.fill.success", &[s(n)]), true);
        return Ok(n);
    }
    if let Val::BlockPred(bi, props, _) = ctx.get("filter") {
        // 옛 fill 은 replace <블록> [meta] — 속성을 다 정한 맞춤만 meta 로 옮긴다 (일부만 정한 것은 미확인: 블록만)
        let b = &table().blocks[*bi];
        let full = props.len() == b.props.len();
        let st = b.state(&{
            let mut v = table().decode(b.default).map(|(_, v)| v).unwrap_or_default();
            for (p, x) in props {
                v[*p] = *x;
            }
            v
        });
        let Some((fid, fmeta)) = legacy_block(st) else { return Err(CmdErr::new("commands.fill.failed", &[])) };
        mode = if full { format!("replace {} {fmeta}", bname(fid)) } else { format!("replace {}", bname(fid)) };
    }
    let nbt = if mode.starts_with("replace ") { String::new() } else { snbt_legacy(&nbt) };
    let line = format!("fill {} {} {} {} {} {} {} {meta} {mode} {nbt}", a.0, a.1, a.2, b.0, b.1, b.2, bname(id));
    let (good, lines) = legacy(srv, &ctx.src, line.trim_end());
    let n = lines
        .iter()
        .find_map(|l| match crate::cmd_tr::parse(l) {
            crate::cmd_tr::Line::Notify { json, .. } => serde_json::from_str::<Value>(json).ok().and_then(|v| v["with"][0].as_str().and_then(|x| x.parse::<i32>().ok())),
            _ => None,
        })
        .unwrap_or(0);
    if !good || n == 0 {
        return Err(CmdErr::new("commands.fill.failed", &[]));
    }
    ok(out, &ctx.src, tr("commands.fill.success", &[s(n)]), true);
    Ok(n)
}

fn summon(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let ty = ctx.get("entity").str().to_string();
    let p = if ctx.has("pos") { coords(ctx, "pos").pos(&ctx.src) } else { ctx.src.pos };
    if !in_world(p.1.floor() as i32) && !(-64.0..320.0).contains(&p.1) {
        return Err(CmdErr::new("commands.summon.invalidPosition", &[]));
    }
    let nbt = match ctx.get("nbt") {
        Val::Compound(c) => Some(c.clone()),
        _ => None,
    };
    let short = ty.strip_prefix("minecraft:").unwrap_or(&ty);
    let before_mob = srv.mobs.list.len();
    let before_other = crate::cmd_sel::other_eids(srv);
    let j = crate::cmd::jnum;
    // ---- content1165 ---- 모드 v5 몹은 이름 그대로 (옛 summon → v5::ent::summon_cmd)
    let line = if ty.starts_with("minecraft:") {
        format!("summon minecraft:{} {} {} {} {}", super::sel::to12(short), j(p.0), j(p.1), j(p.2), snbt_legacy(&nbt))
    } else {
        format!("summon {ty} {} {} {}", j(p.0), j(p.1), j(p.2))
    };
    if !legacy(srv, &ctx.src, line.trim_end()).0 {
        return Err(CmdErr::new("commands.summon.failed", &[]));
    }
    let made = if srv.mobs.list.len() > before_mob {
        Some(Target::Mob(srv.mobs.list.len() - 1))
    } else {
        crate::cmd_sel::other_eids(srv).into_iter().find(|e| !before_other.contains(e)).map(Target::Other)
    };
    let c = match made {
        Some(t) => name_comp(srv, t),
        None => json!({"translate": format!("entity.minecraft.{short}")}),
    };
    ok(out, &ctx.src, tr("commands.summon.success", &[c]), true);
    Ok(1)
}

fn teleport(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let list = if ctx.has("targets") { ents(srv, ctx, "targets", true, false)? } else { vec![entity_src(ctx)?] };
    let j = crate::cmd::jnum;
    let (pos, dest) = if ctx.has("destination") {
        let d = one(srv, ctx, "destination")?;
        (d.pos(srv), Some(d))
    } else {
        (coords(ctx, "location").pos(&ctx.src), None)
    };
    // ---- iscmd2 ---- 회전: rotation (상대면 출처 기준 — dw.a getRotation) 또는 facing (Entity.lookAt: 눈 높이에서 그 점을 봄)
    let facing: Option<(f64, f64, f64)> = if ctx.has("facingLocation") {
        Some(coords(ctx, "facingLocation").pos(&ctx.src))
    } else if ctx.has("facingEntity") {
        let fe = one(srv, ctx, "facingEntity")?;
        let p = fe.pos(srv);
        let eyes = matches!(ctx.get("facingAnchor"), Val::Eyes(true));
        Some(if eyes { (p.0, p.1 + if matches!(fe, Target::Player(_)) { 1.62 } else { 0.0 }, p.2) } else { p })
    } else {
        None
    };
    for &t in &list {
        let rot = if let Val::Rot([y, x]) = ctx.get("rotation") {
            let (px, py) = ctx.src.rot;
            let f = |c: (bool, f64), base: f32| if c.0 { base as f64 + c.1 } else { c.1 };
            Some((f(*y, py), f(*x, px)))
        } else if let Some(fp) = facing {
            let ey = pos.1 + if matches!(t, Target::Player(_)) { 1.62 } else { 0.0 };
            let (dx, dy, dz) = (fp.0 - pos.0, fp.1 - ey, fp.2 - pos.2);
            let h = (dx * dx + dz * dz).sqrt();
            Some(((dz.atan2(dx).to_degrees() - 90.0) as f32 as f64, (-(dy.atan2(h).to_degrees())) as f32 as f64))
        } else {
            None
        };
        // ---- rest165 ---- yq.a(…, db.e() 세계, …): 출처 세계(execute in)가 플레이어 세계와 다르면 차원을 건너 옮긴다
        // (aah.a(aag, x, y, z, 요, 피치) → dim::queue_player Exact). 플레이어 아닌 엔티티의 차원 건너기는 아직 없음 (미구현)
        if let (Some(d), Target::Player(i)) = (ctx.src.dim, t) {
            if d != srv.world.dim {
                let p = &srv.players[i];
                let (yaw, pitch) = rot.map(|(y, x)| (y as f32, x as f32)).unwrap_or((p.yaw, p.pitch));
                crate::dim::queue_player(srv, i, d, crate::dim::How::Exact(pos.0, pos.1, pos.2, yaw, pitch));
                continue;
            }
        }
        let tail = rot.map(|(y, x)| format!(" {} {}", j(y), j(x))).unwrap_or_default();
        legacy(srv, &Src { silent: true, ..ctx.src.clone() }, &format!("tp {} {} {} {}{tail}", who(srv, t), j(pos.0), j(pos.1), j(pos.2)));
    }
    let c = match (dest, list.len()) {
        (Some(d), 1) => tr("commands.teleport.success.entity.single", &[name_comp(srv, list[0]), name_comp(srv, d)]),
        (Some(d), n) => tr("commands.teleport.success.entity.multiple", &[s(n), name_comp(srv, d)]),
        (None, 1) => tr("commands.teleport.success.location.single", &[name_comp(srv, list[0]), s(j(pos.0)), s(j(pos.1)), s(j(pos.2))]),
        (None, n) => tr("commands.teleport.success.location.multiple", &[s(n), s(j(pos.0)), s(j(pos.1)), s(j(pos.2))]),
    };
    ok(out, &ctx.src, c, true);
    Ok(list.len() as i32)
}

// ───────── data (yy) ─────────

fn path_of<'a>(ctx: &'a Ctx, name: &str) -> Option<&'a NbtPath> {
    match ctx.get(name) {
        Val::Path(p) => Some(p),
        _ => None,
    }
}

fn number(t: &Tag) -> Option<f64> {
    match t {
        Tag::Byte(v) => Some(*v as f64),
        Tag::Short(v) => Some(*v as f64),
        Tag::Int(v) => Some(*v as f64),
        Tag::Long(v) => Some(*v as f64),
        Tag::Float(v) => Some(*v as f64),
        Tag::Double(v) => Some(*v),
        _ => None,
    }
}

fn data_get(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let h = data_holder(srv, ctx, "target", "targetPos")?;
    let root = Tag::Compound(h.get(srv)?);
    let Some(p) = path_of(ctx, "path") else {
        ok(out, &ctx.src, h.query(srv, super::snbt::pretty(&root)), false);
        return Ok(1);
    };
    let got = p.get(&root)?;
    if got.len() > 1 {
        return Err(CmdErr::new("commands.data.get.multiple", &[]));
    }
    let t = got[0];
    if let Val::Double(scale) = ctx.get("scale") {
        let Some(v) = number(t) else { return Err(CmdErr::new("commands.data.get.invalid", &[s(&p.text)])) };
        let i = (v * scale).floor() as i32;
        ok(out, &ctx.src, h.got(srv, &p.text, *scale, i), false);
        return Ok(i);
    }
    let i = match t {
        _ if number(t).is_some() => number(t).unwrap().floor() as i32,
        Tag::List(_, l) => l.len() as i32,
        Tag::Bytes(b) => b.len() as i32,
        Tag::Ints(b) => b.len() as i32,
        Tag::Compound(c) => c.0.len() as i32,
        Tag::Str(v) => v.encode_utf16().count() as i32,
        _ => return Err(CmdErr::new("commands.data.get.unknown", &[s(&p.text)])),
    };
    ok(out, &ctx.src, h.query(srv, super::snbt::pretty(t)), false);
    Ok(i)
}

/// CompoundNBT.merge: 묶음끼리는 안으로, 나머지는 덮어쓰기
fn merge(dst: &mut Compound, src: &Compound) {
    for (k, v) in &src.0 {
        match (dst.get_mut(k), v) {
            (Some(Tag::Compound(d)), Tag::Compound(s)) => merge(d, s),
            _ => dst.set(k, v.clone()),
        }
    }
}

fn data_merge(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let h = data_holder(srv, ctx, "target", "targetPos")?;
    let Val::Compound(add) = ctx.get("nbt") else { return Ok(0) };
    let old = h.get(srv)?;
    let mut m = old.clone();
    merge(&mut m, add);
    if m == old {
        return Err(CmdErr::new("commands.data.merge.failed", &[]));
    }
    h.set(srv, m)?;
    ok(out, &ctx.src, h.modified(srv), true);
    Ok(1)
}

fn data_remove(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let h = data_holder(srv, ctx, "target", "targetPos")?;
    let Some(p) = path_of(ctx, "path") else { return Ok(0) };
    let mut root = Tag::Compound(h.get(srv)?);
    let n = p.remove(&mut root)?;
    if n == 0 {
        return Err(CmdErr::new("commands.data.merge.failed", &[]));
    }
    let Tag::Compound(c) = root else { return Ok(0) };
    h.set(srv, c)?;
    ok(out, &ctx.src, h.modified(srv), true);
    Ok(n)
}

fn data_modify(srv: &mut Server, ctx: &Ctx, out: &mut Out) -> R {
    let h = data_holder(srv, ctx, "target", "targetPos")?;
    let Some(p) = path_of(ctx, "targetPath") else { return Ok(0) };
    // ---- iscmd2 ---- yy: 원천 = value <tag> 하나, 또는 from <그릇> [sourcePath] 의 맞는 것들 (길 없으면 그릇 묶음 통째)
    let tags: Vec<Tag> = if let Val::Tag(v) = ctx.get("value") {
        vec![v.clone()]
    } else {
        let sh = data_holder(srv, ctx, "source", "sourcePos")?;
        let root = Tag::Compound(sh.get(srv)?);
        match path_of(ctx, "sourcePath") {
            Some(sp) => sp.get(&root)?.into_iter().cloned().collect(),
            None => vec![root],
        }
    };
    let mut root = Tag::Compound(h.get(srv)?);
    let n = if has_lit(ctx, "set") {
        // Iterables.getLast(원천)
        let Some(last) = tags.last() else { return Ok(0) };
        p.set(&mut root, last)?
    } else if has_lit(ctx, "merge") {
        // ei.g.a(Tag, CompoundTag::new) getOrCreate → 묶음마다 합치기 (원천도 묶음이어야)
        let mut add = Compound::default();
        for t in &tags {
            let Tag::Compound(c) = t else { return Err(CmdErr::new("commands.data.modify.expected_object", &[s(super::snbt::to_string(t))])) };
            merge(&mut add, c);
        }
        let mut bad: Option<String> = None;
        let n = p.apply_last(&mut root, true, &mut |parent, last| {
            let slot = match (last, parent) {
                (super::data::PNode::Child(k), Tag::Compound(c)) => {
                    if c.get(k).is_none() {
                        c.set(k, Tag::Compound(Compound::default()));
                    }
                    c.get_mut(k)
                }
                _ => None,
            };
            match slot {
                Some(Tag::Compound(c)) => {
                    let before = c.clone();
                    merge(c, &add);
                    (*c != before) as i32
                }
                Some(t) => {
                    bad.get_or_insert(super::snbt::to_string(t));
                    0
                }
                None => 0,
            }
        })?;
        if let Some(b) = bad {
            return Err(CmdErr::new("commands.data.modify.expected_object", &[s(b)]));
        }
        n
    } else {
        // insert <index> · prepend = 0 · append = -1 (끝)
        let idx = if has_lit(ctx, "prepend") {
            0
        } else if has_lit(ctx, "append") {
            -1
        } else {
            ctx.get("index").int()
        };
        let mut bad: Option<String> = None;
        let mut bad_idx = false;
        let n = p.apply_last(&mut root, true, &mut |parent, last| {
            let slot = match (last, parent) {
                (super::data::PNode::Child(k), Tag::Compound(c)) => {
                    if c.get(k).is_none() {
                        c.set(k, Tag::List(0, vec![]));
                    }
                    c.get_mut(k)
                }
                (super::data::PNode::Index(i), Tag::List(_, l)) => {
                    let j = if *i < 0 { l.len() as i32 + i } else { *i };
                    if j >= 0 { l.get_mut(j as usize) } else { None }
                }
                _ => None,
            };
            match slot {
                Some(Tag::List(id, l)) => {
                    // CollectionTag.addTag: 자리 밖이면 invalid_index, 꼴이 다르면 못 넣음
                    let len = l.len() as i32;
                    let at = if idx < 0 { len + idx + 1 } else { idx };
                    if at < 0 || at > len {
                        bad_idx = true;
                        return 0;
                    }
                    let mut changed = 0;
                    for (k, t) in tags.iter().enumerate() {
                        if !l.is_empty() && *id != t.id() {
                            continue;
                        }
                        if l.is_empty() {
                            *id = t.id();
                        }
                        l.insert(at as usize + k, t.clone());
                        changed = 1;
                    }
                    changed
                }
                Some(t) => {
                    bad.get_or_insert(super::snbt::to_string(t));
                    0
                }
                None => 0,
            }
        })?;
        if bad_idx {
            return Err(CmdErr::new("commands.data.modify.invalid_index", &[s(idx)]));
        }
        if let Some(b) = bad {
            return Err(CmdErr::new("commands.data.modify.expected_list", &[s(b)]));
        }
        n
    };
    if n == 0 {
        return Err(CmdErr::new("commands.data.merge.failed", &[]));
    }
    let Tag::Compound(c) = root else { return Ok(0) };
    h.set(srv, c)?;
    ok(out, &ctx.src, h.modified(srv), true);
    Ok(n)
}
