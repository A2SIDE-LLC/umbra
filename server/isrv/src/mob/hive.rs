//! ---- raid1165 ---- 1.16.5 벌집·벌통 (정품 BeehiveBlockEntity ccg · BeehiveBlock buk · CampfireBlock.isSmokeyPos buy.a). 1.16.5 서버에서만.
//!
//! 블록 엔티티는 isflat 구조 그대로 청크 `TileEntities` 의 1.16 모양 compound 하나 (`id: "minecraft:beehive"`, x/y/z, `Bees`, `FlowerPos`) —
//! anvil.rs tiles_down/up 은 모르는 1.16 id 를 그대로 두므로 정품 세계와 바이트까지 같은 꼴로 오간다. 따로 캐시를 들지 않고 그 NBT 를 직접 읽고 고친다.
//! 벌 칸 하나 = {EntityData: 벌 저장 NBT(UUID 뺌), TicksInHive, MinOccupationTicks}. 틱은 벌이 든 벌집만 (`LIVE` 목록 — 청크를 읽을 때·벌이 들 때 넣음).
//!
//! 정품 1.16.5 대조 (공식/난독): BeehiveBlockEntity ccg (addOccupantWithPresetTicks a(aqa,boolean,int) · releaseOccupant a(ceh,a,List,b) ·
//! setBeeReleaseData a(int,baa) · tickOccupants y · tick aj_ · isFireNearby d · setChanged X_ · load/save · BeeData ccg.a · BeeReleaseStatus ccg.b) ·
//! BeehiveBlock buk (use a(ceh,brx,fx,bfw,aot,dcj) 가위 → 벌집 조각 3 · 병 → 꿀병, angerNearbyBees b(brx,fx), playerDestroy a(…, ccj, bmb),
//! resetHoneyLevel a(brx,ceh,fx), updateShape 불 옆 → 비상 방출, 비교기 = honey_level) · CampfireBlock.isSmokeyPos buy.a(brx,fx) ·
//! 소리 SoundEvents BEEHIVE_ENTER aF · BEEHIVE_EXIT aG · BEEHIVE_SHEAR aH · BEEHIVE_WORK aI · BOTTLE_FILL bb.

use crate::nbt::{Compound, Tag};
use crate::proto::Item;
use crate::server::Server;
use crate::world::World;
use std::cell::RefCell;
use std::collections::BTreeSet;

pub const TE_ID: &str = "minecraft:beehive";
/// ccg.h isFull: 3 마리
pub const MAX_BEES: usize = 3;

/// 벌이 나오는 까닭 (ccg.b)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Release {
    /// a HONEY_DELIVERED
    Honey,
    /// b BEE_RELEASED
    Released,
    /// c EMERGENCY
    Emergency,
}

thread_local! {
    /// 벌이 든 벌집 (차원, 자리) — 틱 목록
    static LIVE: RefCell<BTreeSet<(i32, (i32, i32, i32))>> = RefCell::new(BTreeSet::new());
}

/// 벌집·벌통 블록인가 (aed.aj beehives 태그 = beehive · bee_nest). (블록, 상태 순번)
pub fn hive_block(raw: u16) -> Option<(&'static crate::flat::Blk, usize)> {
    crate::flat::ext(raw).filter(|(b, _)| matches!(b.local(), "beehive" | "bee_nest"))
}

/// buk.b honey_level (0..5)
pub fn honey(raw: u16) -> i32 {
    hive_block(raw).and_then(|(b, i)| b.get(i, "honey_level").and_then(|v| v.parse().ok())).unwrap_or(0)
}

pub fn with_honey(raw: u16, n: i32) -> u16 {
    match hive_block(raw) {
        Some((b, i)) => b.raw(b.with(i, "honey_level", &n.clamp(0, 5).to_string())),
        None => raw,
    }
}

/// buk.a facing → (dx, dz)
pub fn facing(raw: u16) -> (i32, i32) {
    match hive_block(raw).and_then(|(b, i)| b.get(i, "facing")) {
        Some("north") => (0, -1),
        Some("south") => (0, 1),
        Some("west") => (-1, 0),
        _ => (1, 0),
    }
}

fn at(c: &Compound, p: (i32, i32, i32)) -> bool {
    c.int("x") == p.0 as i64 && c.int("y") == p.1 as i64 && c.int("z") == p.2 as i64
}

/// 그 자리의 벌집 블록 엔티티 (읽기)
pub fn tile(w: &World, p: (i32, i32, i32)) -> Option<&Compound> {
    let ch = w.chunks.get(&(p.0 >> 4, p.2 >> 4))?;
    ch.extra.list("TileEntities").iter().filter_map(|t| t.compound()).find(|c| at(c, p) && c.str("id") == TE_ID)
}

/// ccg.j getOccupantCount
pub fn occupants(w: &World, p: (i32, i32, i32)) -> usize {
    tile(w, p).map(|t| t.list("Bees").len()).unwrap_or(0)
}

/// 블록 엔티티 (쓰기 — 없으면 만듦: 정품은 블록이 놓일 때 ccg 를 만든다, isrv 는 처음 쓸 때)
fn tile_mut(srv: &mut Server, p: (i32, i32, i32)) -> &mut Compound {
    let c = srv.world.load_chunk(p.0 >> 4, p.2 >> 4);
    c.dirty = true;
    if !matches!(c.extra.get("TileEntities"), Some(Tag::List(..))) {
        c.extra.set("TileEntities", Tag::List(10, vec![]));
    }
    let Some(Tag::List(_, v)) = c.extra.get_mut("TileEntities") else { unreachable!() };
    let k = match v.iter().position(|t| t.compound().is_some_and(|c| at(c, p) && c.str("id") == TE_ID)) {
        Some(k) => k,
        None => {
            // 다른 블록 엔티티가 그 자리에 남아 있으면 지운다 (블록이 벌집이니 정품엔 하나뿐)
            v.retain(|t| !t.compound().is_some_and(|c| at(c, p)));
            let mut c = Compound::new();
            c.set("id", Tag::Str(TE_ID.into()));
            c.set("x", Tag::Int(p.0));
            c.set("y", Tag::Int(p.1));
            c.set("z", Tag::Int(p.2));
            c.set("Bees", Tag::List(10, vec![]));
            v.push(Tag::Compound(c));
            v.len() - 1
        }
    };
    match &mut v[k] {
        Tag::Compound(c) => c,
        _ => unreachable!(),
    }
}

fn bees_mut(t: &mut Compound) -> &mut Vec<Tag> {
    if !matches!(t.get("Bees"), Some(Tag::List(..))) {
        t.set("Bees", Tag::List(10, vec![]));
    }
    match t.get_mut("Bees") {
        Some(Tag::List(_, v)) => v,
        _ => unreachable!(),
    }
}

/// mp.a(fx) NbtUtils.writeBlockPos
pub fn pos_tag(p: (i32, i32, i32)) -> Tag {
    let mut c = Compound::new();
    c.set("X", Tag::Int(p.0));
    c.set("Y", Tag::Int(p.1));
    c.set("Z", Tag::Int(p.2));
    Tag::Compound(c)
}

/// mp.b(md) readBlockPos
pub fn pos_of(c: &Compound) -> (i32, i32, i32) {
    (c.int("X") as i32, c.int("Y") as i32, c.int("Z") as i32)
}

/// 청크를 읽었을 때 (world.rs load_chunk) — 벌이 든 벌집을 틱 목록에
pub fn on_load(dim: i32, extra: &Compound) {
    if !crate::flat::on() {
        return;
    }
    for t in extra.list("TileEntities").iter().filter_map(|t| t.compound()) {
        if t.str("id") == TE_ID && !t.list("Bees").is_empty() {
            let p = (t.int("x") as i32, t.int("y") as i32, t.int("z") as i32);
            LIVE.with(|l| l.borrow_mut().insert((dim, p)));
        }
    }
}

/// buy.a isSmokeyPos: 아래 1..5 칸 안에 켜진 모닥불 (연기를 막는 칸이면 그 아래 칸만 보고 끝)
pub fn sedated(w: &World, p: (i32, i32, i32)) -> bool {
    for k in 1..=5 {
        let raw = w.get(p.0, p.1 - k, p.2);
        if lit_campfire(raw) {
            return true;
        }
        // dde.c(VIRTUAL_FENCE_POST, 충돌 모양, ONLY_SECOND…): 가운데 기둥(6..10 × 0..16 × 6..10) 과 겹치는 충돌 모양 —
        // 근사: 칸이 충돌 상자를 가짐 (반 블록·울타리처럼 기둥을 비키는 모양은 다를 수 있음 — 미확인)
        if crate::block::row(raw >> 4).solid {
            return lit_campfire(w.get(p.0, p.1 - k - 1, p.2));
        }
    }
    false
}

/// buy.g isLitCampfire: aed.ay campfires 태그 + lit
fn lit_campfire(raw: u16) -> bool {
    crate::flat::ext(raw).is_some_and(|(b, i)| matches!(b.local(), "campfire" | "soul_campfire") && b.get(i, "lit") == Some("true"))
}

/// ccg.d isFireNearby: ±1 정육면체에 불 (bws BaseFireBlock = 불 51 · 영혼 불)
fn fire_near(w: &World, p: (i32, i32, i32)) -> bool {
    for dx in -1..=1 {
        for dy in -1..=1 {
            for dz in -1..=1 {
                let raw = w.get(p.0 + dx, p.1 + dy, p.2 + dz);
                if raw >> 4 == 51 || crate::flat::ext(raw).is_some_and(|(b, _)| b.local() == "soul_fire") {
                    return true;
                }
            }
        }
    }
    false
}

/// ccg.a(aqa, boolean, int) addOccupantWithPresetTicks — 벌을 벌집에 넣음 (3 마리 미만일 때). 넣었으면 true
pub fn add_occupant(srv: &mut Server, eid: i32, p: (i32, i32, i32), nectar: bool) -> bool {
    if occupants(&srv.world, p) >= MAX_BEES || hive_block(srv.world.get(p.0, p.1, p.2)).is_none() {
        return false;
    }
    let Some(k) = srv.mobs.list.iter().position(|m| m.eid == eid && !m.removed && m.alive()) else { return false };
    // stopRiding · ejectPassengers — 벌은 타지 않음 (미확인: 무언가 탄 벌)
    let m = &srv.mobs.list[k];
    let mut data = super::store::write(m);
    data.remove("UUID");
    data.remove("UUIDMost");
    data.remove("UUIDLeast");
    let bee_flower = super::m16::st(m).and_then(|s| s.flower);
    let mut row = Compound::new();
    row.set("EntityData", Tag::Compound(data));
    row.set("TicksInHive", Tag::Int(0));
    // ccg.a: 꿀이 있으면 2400, 없으면 600
    row.set("MinOccupationTicks", Tag::Int(if nectar { 2400 } else { 600 }));
    let coin = srv.mobs.rng().next_bool();
    let t = tile_mut(srv, p);
    let hive_flower = t.compound("FlowerPos").map(pos_of);
    bees_mut(t).push(Tag::Compound(row));
    // 벌이 꽃 자리를 알고 (벌집이 모르거나 반반) → 벌집 꽃 자리
    if let Some(f) = bee_flower {
        if hive_flower.is_none() || coin {
            t.set("FlowerPos", pos_tag(f));
        }
    }
    super::sound(srv, "block.beehive.enter", p.0 as f64, p.1 as f64, p.2 as f64, 1.0, 1.0);
    if let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == eid) {
        m.removed = true;
    }
    let dim = srv.world.dim;
    LIVE.with(|l| l.borrow_mut().insert((dim, p)));
    true
}

/// ccg.a(ceh, a, List, b) releaseOccupant. 나왔으면 Some(eid)
fn release_one(srv: &mut Server, p: (i32, i32, i32), row: &Compound, why: Release) -> Option<Option<i32>> {
    // 밤이거나 비가 오면 (비상 아니면) 안 나옴
    if why != Release::Emergency && (night(srv) || raining(srv)) {
        return None;
    }
    let raw = srv.world.get(p.0, p.1, p.2);
    let (fx, fz) = facing(raw);
    let front = (p.0 + fx, p.1, p.2 + fz);
    // 앞 칸 충돌 모양이 비지 않으면 막힘
    let blocked = crate::block::row(srv.world.get(front.0, front.1, front.2) >> 4).solid;
    if blocked && why != Release::Emergency {
        return None;
    }
    let mut data = row.compound("EntityData").cloned().unwrap_or_default();
    data.remove("Passengers");
    data.remove("Leash");
    data.remove("UUID");
    // aee.d beehive_inhabitants 태그 = 벌
    if data.str("id") != "minecraft:bee" && super::kinds::Kind::from_save_id(data.str("id")) != Some(super::Kind::M16(super::m16::N16::Bee)) {
        return Some(None);
    }
    let seed = srv.mobs.rng().next_long();
    let Some(mut bee) = super::store::read(&data, seed) else { return Some(None) };
    let ticks = row.int("TicksInHive") as i32;
    let hive_flower = tile(&srv.world, p).and_then(|t| t.compound("FlowerPos")).map(pos_of);
    let r = srv.mobs.rng().next_float();
    if let Some(s) = super::m16::st_mut(&mut bee) {
        // 벌집이 꽃 자리를 알고 벌은 모르면 0.9 로 알려 줌
        if let Some(f) = hive_flower {
            if s.flower.is_none() && r < 0.9 {
                s.flower = Some(f);
            }
        }
    }
    if why == Release::Honey {
        // baa.fb dropOffNectar
        super::bee::drop_nectar(&mut bee);
        let lvl = honey(raw);
        if lvl < 5 {
            let mut add = if srv.mobs.rng().next_int_n(100) == 0 { 2 } else { 1 };
            if lvl + add > 5 {
                add -= 1;
            }
            crate::tick::set_block(srv, p.0, p.1, p.2, with_honey(raw, lvl + add));
            crate::redstone_diode::notify_comparators(srv, p);
        }
    }
    // ccg.a(int, baa) setBeeReleaseData: 나이를 머문 틱만큼 0 쪽으로, 사랑 시간 줄임, 꽃가루 없는 틱 0
    super::bee::release_data(&mut bee, ticks);
    let (w, h) = (bee.b.width as f64, bee.b.height as f64);
    let off = if blocked { 0.0 } else { 0.55 + w / 2.0 };
    let x = p.0 as f64 + 0.5 + off * fx as f64;
    let y = p.1 as f64 + 0.5 - h / 2.0;
    let z = p.2 as f64 + 0.5 + off * fz as f64;
    let (yaw, pitch) = (bee.yaw, bee.pitch);
    bee.place(x, y, z, yaw, pitch);
    super::sound(srv, "block.beehive.exit", p.0 as f64, p.1 as f64, p.2 as f64, 1.0, 1.0);
    let eid = super::add(srv, bee);
    Some(srv.mobs.list.iter().any(|m| m.eid == eid).then_some(eid))
}

/// ccg.a(ceh, b) releaseAllOccupants: 나오는 칸만 지움. 나온 벌 eid 들
fn release_all(srv: &mut Server, p: (i32, i32, i32), why: Release) -> Vec<i32> {
    let rows: Vec<Compound> = tile(&srv.world, p).map(|t| t.list("Bees").iter().filter_map(|b| b.compound().cloned()).collect()).unwrap_or_default();
    let mut keep = Vec::new();
    let mut out = Vec::new();
    for r in rows {
        match release_one(srv, p, &r, why) {
            Some(Some(e)) => out.push(e),
            Some(None) => {}
            None => keep.push(Tag::Compound(r)),
        }
    }
    if tile(&srv.world, p).is_some() {
        let t = tile_mut(srv, p);
        *bees_mut(t) = keep;
    }
    out
}

/// ccg.a(bfw, ceh, b) emptyAllLivingFromHive: 나온 벌 중 16 칸 안이면, 연기 없으면 그 플레이어에게 화냄 / 연기면 400 틱 못 들어감
pub fn empty_all(srv: &mut Server, player: Option<usize>, p: (i32, i32, i32), why: Release) {
    let bees = release_all(srv, p, why);
    let smoke = sedated(&srv.world, p);
    let pl = player.map(|i| (srv.players[i].eid, srv.players[i].uuid, (srv.players[i].x, srv.players[i].y, srv.players[i].z)));
    for e in bees {
        let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == e) else { continue };
        let Some((peid, puuid, pp)) = pl else { continue };
        let d = (m.b.pos.x - pp.0).powi(2) + (m.b.pos.y - pp.1).powi(2) + (m.b.pos.z - pp.2).powi(2);
        if d <= 16.0 {
            if !smoke {
                super::bee::anger_at(m, peid, puuid);
            } else if let Some(s) = super::m16::st_mut(m) {
                s.bee_stay_out = 400;
            }
        }
    }
}

/// buk.b(brx, fx) angerNearbyBees: 8·6·8 안 대상 없는 벌 → 그 상자 안 아무 플레이어
fn anger_nearby(srv: &mut Server, p: (i32, i32, i32)) {
    let (lo, hi) = ((p.0 as f64 - 8.0, p.1 as f64 - 6.0, p.2 as f64 - 8.0), (p.0 as f64 + 9.0, p.1 as f64 + 7.0, p.2 as f64 + 9.0));
    let inside = |x: f64, y: f64, z: f64| x >= lo.0 && x <= hi.0 && y >= lo.1 && y <= hi.1 && z >= lo.2 && z <= hi.2;
    let bees: Vec<i32> = srv.mobs.list.iter().filter(|m| m.kind == super::Kind::M16(super::m16::N16::Bee) && !m.removed && inside(m.b.pos.x, m.b.pos.y, m.b.pos.z)).map(|m| m.eid).collect();
    if bees.is_empty() {
        return;
    }
    let players: Vec<(i32, u128)> = srv.players.iter().filter(|q| q.joined && !q.dead && inside(q.x, q.y, q.z)).map(|q| (q.eid, q.uuid)).collect();
    for e in bees {
        if players.is_empty() {
            break;
        }
        let pick = players[srv.mobs.rng().next_int_n(players.len() as i32) as usize];
        if let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == e) {
            if m.attack_target.is_none() {
                super::bee::anger_at(m, pick.0, pick.1);
            }
        }
    }
}

/// buk.a(ceh, brx, fx, bfw, aot, dcj) use: 꿀 5 단계에서 가위 → 벌집 조각 3 / 유리병 → 꿀병. 처리했으면 true
pub fn use_block(srv: &mut Server, i: usize, p: (i32, i32, i32)) -> bool {
    let raw = srv.world.get(p.0, p.1, p.2);
    if hive_block(raw).is_none() || honey(raw) < 5 {
        return false;
    }
    let Some(held) = srv.players[i].inv.held_item().cloned() else { return false };
    let (px, py, pz) = (srv.players[i].x, srv.players[i].y, srv.players[i].z);
    let done = if held.id == 359 {
        // 가위: 소리 BEEHIVE_SHEAR (PLAYERS) · 벌집 조각 3 떨굼 (Block.popResource) · 가위 1 닳음
        // 정품 world.playSound(player, …): 쓴 사람은 빼고 보냄 (그 클라가 예측해 스스로 냄)
        let me = srv.players[i].eid;
        super::sound_except(srv, Some(me), "block.beehive.shear", px, py, pz, 1.0, 1.0);
        if let Some(hc) = crate::flat::item_named("honeycomb") {
            pop(srv, p, Item::new(hc.id as i16, 3, 0));
        }
        super::living::damage_held_use(srv, i);
        true
    } else if held.id == 374 {
        // 유리병: 1 줄이고 소리 BOTTLE_FILL · 꿀병 (손이 비면 손에, 아니면 넣거나 떨굼)
        // 정품 world.playSound(player, …): 쓴 사람은 빼고 보냄 (그 클라가 예측해 스스로 냄)
        let me = srv.players[i].eid;
        super::sound_except(srv, Some(me), "item.bottle.fill", px, py, pz, 1.0, 1.0);
        if let Some(hb) = crate::flat::item_named("honey_bottle") {
            let it = Item::new(hb.id as i16, 1, 0);
            let creative = srv.players[i].creative();
            let h = srv.players[i].inv.held;
            if !creative {
                if let Some(x) = &mut srv.players[i].inv.main[h] {
                    x.count -= 1;
                    if x.count <= 0 {
                        srv.players[i].inv.main[h] = None;
                    }
                }
            }
            if srv.players[i].inv.main[h].is_none() {
                srv.players[i].inv.main[h] = Some(it);
                srv.send_slot(i, 36 + h as i16);
            } else {
                srv.send_slot(i, 36 + h as i16);
                if let Some(left) = srv.players[i].inv.add(it) {
                    crate::entity::spawn_item(srv, px, py, pz, left, true);
                } else {
                    srv.send_inventory(i);
                }
            }
        }
        true
    } else {
        false
    };
    if !done {
        return false;
    }
    if !sedated(&srv.world, p) {
        // 벌이 들어 있으면 둘레 벌 화나게 → releaseBeesAndResetHoneyLevel (비상)
        if occupants(&srv.world, p) > 0 {
            anger_nearby(srv, p);
        }
        reset_honey(srv, p);
        empty_all(srv, Some(i), p, Release::Emergency);
    } else {
        reset_honey(srv, p);
    }
    true
}

/// buk.a(brx, ceh, fx) resetHoneyLevel (깃발 3)
fn reset_honey(srv: &mut Server, p: (i32, i32, i32)) {
    let raw = srv.world.get(p.0, p.1, p.2);
    crate::tick::set_block(srv, p.0, p.1, p.2, with_honey(raw, 0));
    crate::redstone_diode::notify_comparators(srv, p);
}

/// Block.popResource: 칸 가운데 ±0.25 에 떨굼 (줍기 지연 10)
fn pop(srv: &mut Server, p: (i32, i32, i32), it: Item) {
    let r = |s: &mut Server| s.mobs.rng().next_float() as f64 * 0.5 + 0.25;
    let (dx, dy, dz) = (r(srv), r(srv), r(srv));
    crate::entity::spawn_item(srv, p.0 as f64 + dx, p.1 as f64 + dy, p.2 as f64 + dz, it, true);
}

/// buk.a(brx, bfw, fx, ceh, ccj, bmb) playerDestroy — 부순 사람이 있고 섬세한 손길이 없으면 비상 방출 + 둘레 벌 화남.
/// tick::break_block 이 블록·타일을 지우기 전에 부름
pub fn on_break(srv: &mut Server, x: i32, y: i32, z: i32, by: Option<usize>) {
    if !crate::flat::on() || hive_block(srv.world.get(x, y, z)).is_none() {
        return;
    }
    let p = (x, y, z);
    let silk = by.is_some_and(|i| srv.players[i].inv.held_item().is_some_and(|it| crate::enchant::level(Some(it), 33) > 0));
    if by.is_some() && !silk {
        empty_all(srv, by, p, Release::Emergency);
        anger_nearby(srv, p);
    } else if by.is_none() {
        // 폭발·피스톤 등 (getDrops 의 TNT·크리퍼·마녀 해골·위더·TNT 수레 갈래는 비상 방출)
        empty_all(srv, None, p, Release::Emergency);
    }
    let dim = srv.world.dim;
    LIVE.with(|l| l.borrow_mut().remove(&(dim, p)));
}

/// ccg.aj_ tick (벌이 든 벌집마다): tickOccupants → 0.005 로 BEEHIVE_WORK · setChanged 의 불 옆 검사
pub fn tick(srv: &mut Server) {
    if !crate::flat::on() {
        return;
    }
    let dim = srv.world.dim;
    let list: Vec<(i32, i32, i32)> = LIVE.with(|l| l.borrow().iter().filter(|(d, _)| *d == dim).map(|(_, p)| *p).collect());
    for p in list {
        if !srv.world.is_loaded(p.0 >> 4, p.2 >> 4) || hive_block(srv.world.get(p.0, p.1, p.2)).is_none() || tile(&srv.world, p).is_none() {
            LIVE.with(|l| l.borrow_mut().remove(&(dim, p)));
            continue;
        }
        tick_one(srv, p);
        if occupants(&srv.world, p) == 0 {
            LIVE.with(|l| l.borrow_mut().remove(&(dim, p)));
        }
    }
}

fn tick_one(srv: &mut Server, p: (i32, i32, i32)) {
    // ccg.X_ setChanged → isFireNearby 면 비상 (정품은 블록 엔티티가 바뀔 때마다 — isrv 는 틱마다 본다: 불이 붙은 틱에 나옴)
    if fire_near(&srv.world, p) {
        empty_all(srv, None, p, Release::Emergency);
        return;
    }
    // ccg.y tickOccupants: 머문 틱 > 최소 → 꿀 있으면 HONEY_DELIVERED 아니면 BEE_RELEASED, 나오면 지움. 그리고 머문 틱 +1
    let rows: Vec<Compound> = tile(&srv.world, p).map(|t| t.list("Bees").iter().filter_map(|b| b.compound().cloned()).collect()).unwrap_or_default();
    let mut keep = Vec::new();
    for mut r in rows {
        let ticks = r.int("TicksInHive") as i32;
        if ticks > r.int("MinOccupationTicks") as i32 {
            let why = if r.compound("EntityData").is_some_and(|d| d.boolean("HasNectar")) { Release::Honey } else { Release::Released };
            if release_one(srv, p, &r, why).is_some() {
                continue;
            }
        }
        r.set("TicksInHive", Tag::Int(ticks + 1));
        keep.push(Tag::Compound(r));
    }
    let n = keep.len();
    if tile(&srv.world, p).is_some() {
        let t = tile_mut(srv, p);
        *bees_mut(t) = keep;
    }
    if n > 0 && srv.mobs.rng().next_double() < 0.005 {
        super::sound(srv, "block.beehive.work", p.0 as f64 + 0.5, p.1 as f64, p.2 as f64 + 0.5, 1.0, 1.0);
    }
}

/// brx.N isNight: 고정 시간 차원(네더·엔드) 아니고 낮이 아님 (skyDarken ≥ 4)
pub fn night(srv: &Server) -> bool {
    srv.world.dim == 0 && {
        let rain = crate::weather::rain_strength(srv);
        let thunder = crate::weather::thunder_strength(srv);
        super::sky_subtracted(srv.level.day_time(), rain, thunder) >= 4
    }
}

/// brx.X isRaining
pub fn raining(srv: &Server) -> bool {
    srv.world.dim == 0 && crate::weather::is_raining(srv)
}

/// 벌이 꽉 찼나 (ccg.h) — AI 가 읽음
pub fn full(w: &World, p: (i32, i32, i32)) -> bool {
    occupants(w, p) >= MAX_BEES
}

/// 벌집 불 옆 (baa.ff isHiveNearFire → ccg.d)
pub fn near_fire(w: &World, p: (i32, i32, i32)) -> bool {
    tile(w, p).is_some() && fire_near(w, p)
}

/// 시험용: 틱 목록 비우기
#[cfg(test)]
pub fn clear_live() {
    LIVE.with(|l| l.borrow_mut().clear());
}
