//! ---- bug1165 ---- 1.16.5 서버의 플레이어 쇠뇌·삼지창 (싱글 Umbra 1.16.5 에서 쇠뇌가 안 쏴지고 삼지창이 안 던져지던 것).
//! 그전엔 드라운드 삼지창(mob_trident)만 있고, 플레이어가 든 쇠뇌·삼지창(확장 번호 아이템)은 use_item 에서 아무 갈래도 안 타
//! 쓰기가 시작되지 않았다 (그리고 32 틱 뒤 「먹기 끝」 갈래가 using 을 지웠다).
//!
//! 정품 1.16.5 대조 (난독 → 공식):
//! - bkt CrossbowItem: a(brx,bfw,aot) use · a(bmb,brx,aqm,int) releaseUsing · a(aqm,bmb) tryLoadProjectiles · a(aqm,bmb,bmb,bool,bool) loadProjectile ·
//!   b(bmb,bmb) addChargedProjectile · a(brx,aqm,aot,bmb,float,float) performShooting · a(brx,aqm,aot,bmb,bmb,float,bool,float,float,float) shootProjectile ·
//!   a(brx,aqm,bmb,bmb) getArrow · a(Random)/a(bool) getShotPitches · a(brx,aqm,bmb) onCrossbowShot · a(brx,aqm,bmb,int) onUseTick · g getChargeDuration ·
//!   e_ getUseDuration (장전 + 3) · m(bmb) getShootingPower (폭죽 1.6, 아니면 3.15)
//! - bmo ProjectileWeaponItem (a = ARROW_ONLY, b = ARROW_OR_FIREWORK; 쇠뇌는 손 = b, 인벤토리 = a) · bfw.f(bmb) Player.getProjectile
//! - bnm TridentItem: use (손상 ≥ 최대−1 실패, 급류인데 물·비 아니면 실패) · releaseUsing (쓴 틱 ≥ 10, 급류 ≤ 0 이거나 aF 물·비)
//! - bgy ThrownTrident (j tick 충성 귀환, a(dck) 맞힘 8 + 찌르기·집전, a_ playerTouch 주인만, h tickDespawn, s 물 관성 0.99)
//! - bga AbstractArrow (생성자: 눈 높이 − 0.1, 주인이 플레이어면 pickup ALLOWED · a_ playerTouch) · bgm Projectile.shoot (정규화 + 가우스 × 0.0075 × 부정확)
//! - aqa.i(1.0)/f(1.0) getUpVector·getViewVector (calculateViewVector) · d Quaternion · g Vector3f.transform
//!
//! 정품과 다른 점(남은 것): 관통(piercing) 없음 · 쇠뇌 폭죽은 비스듬히 나는 로켓만(맞힘·폭발 피해 없음 — 서버 폭죽이 1.8 본문) ·
//! 급류 회전 공격(startAutoSpinAttack 피해) 없음(밀기는 클라 몫) · 던진 삼지창은 청크에 저장 안 됨 · 통계·발전과제(Ol' Betsy 등) 없음.

use super::{blank, destroy, mcos, msin, rng, sound, spawn, Arrow};
use crate::enchant;
use crate::nbt::{Compound, Tag};
use crate::proto::Item;
use crate::server::Server;
use std::cell::RefCell;
use std::collections::HashMap;

fn ext_id(name: &str) -> Option<i16> {
    crate::flat::on().then(|| crate::flat::item_named(name).map(|x| x.id as i16)).flatten()
}

pub fn is_crossbow(id: i16) -> bool {
    ext_id("crossbow") == Some(id)
}

pub fn is_trident(id: i16) -> bool {
    ext_id("trident") == Some(id)
}

/// 쓰기가 32 틱(먹기)으로 끝나지 않는 것 — 쇠뇌는 useOnRelease, 삼지창은 72000
pub fn long_use(id: i16) -> bool {
    is_crossbow(id) || is_trident(id)
}

/// 마법 레벨 — 서버 안 숫자 번호(v1165/item.rs ENCH, 1.14+ 는 72..75) 또는 문자열 id
pub fn ench(it: &Item, name: &str, num: Option<i16>) -> i32 {
    let full = format!("minecraft:{name}");
    let Some(t) = &it.tag else { return 0 };
    let mut best = 0;
    for e in t.list("ench").iter().filter_map(|e| e.compound()) {
        let hit = match e.get("id") {
            Some(Tag::Str(s)) => s == &full || s == name,
            Some(v) => num.is_some_and(|n| v.int() == Some(n as i64)),
            None => false,
        };
        if hit {
            best = best.max(e.int("lvl") as i32);
        }
    }
    best
}

// 1.12 ench 번호 공간 (v1165/item.rs ENCH 와 같은 번호)
const LOYALTY: i16 = 65;
const IMPALING: i16 = 66;
const RIPTIDE: i16 = 67;
const CHANNELING: i16 = 68;
const MULTISHOT: i16 = 72;
const QUICK_CHARGE: i16 = 73;

thread_local! {
    /// 플레이어 eid → bkt.c / bkt.d (startSoundPlayed · midLoadSoundPlayed). 정품은 아이템 하나에 붙은 칸이라 모두가 같이 쓴다 — 사람마다 따로 둠
    static LOAD_SND: RefCell<HashMap<i32, (bool, bool)>> = RefCell::new(HashMap::new());
}

// ───────── 아이템 ↔ 1.16 꼴 compound (ChargedProjectiles 안) ─────────

/// 서버 아이템 → 1.16 ItemStack.save 꼴 {id:"minecraft:…", Count:b, tag:{…}} (와이어가 안쪽은 바꾸지 않으므로 처음부터 1.16 꼴로 둔다)
fn save16(it: &Item) -> Option<Compound> {
    let id16 = crate::v1165::tables::item16(it.id, it.damage)?;
    let name = crate::v1165::tables::item_name16(id16)?;
    let mut c = Compound::new();
    c.set("id", Tag::Str(format!("minecraft:{}", name.trim_start_matches("minecraft:"))));
    c.set("Count", Tag::Byte(it.count));
    if let Some(t) = it.tag.as_ref().filter(|t| !t.0.is_empty()) {
        c.set("tag", Tag::Compound(t.clone()));
    }
    Some(c)
}

/// 1.16 꼴 compound → 서버 아이템
fn load16(c: &Compound) -> Option<Item> {
    let name = c.str("id").trim_start_matches("minecraft:");
    let id16 = (0..2000).find(|&i| crate::v1165::tables::item_name16(i).is_some_and(|n| n.trim_start_matches("minecraft:") == name))?;
    let (id, meta) = crate::v1165::tables::item12(id16)?;
    let mut it = Item::new(id, (c.int("Count") as i8).max(1), meta);
    it.tag = c.compound("tag").cloned();
    Some(it)
}

// ───────── 쇠뇌 bkt ─────────

/// bkt.d isCharged
pub fn charged(it: &Item) -> bool {
    it.tag.as_ref().is_some_and(|t| t.int("Charged") != 0)
}

/// bkt.g getChargeDuration
pub fn charge_ticks(it: &Item) -> i32 {
    let q = ench(it, "quick_charge", Some(QUICK_CHARGE));
    if q == 0 {
        25
    } else {
        25 - 5 * q
    }
}

fn set_charged(it: &mut Item, v: bool) {
    it.tag.get_or_insert_with(Compound::new).set("Charged", Tag::Byte(v as i8));
}

fn charged_list(it: &Item) -> Vec<Item> {
    it.tag.as_ref().map(|t| t.list("ChargedProjectiles").iter().filter_map(|e| e.compound()).filter_map(load16).collect()).unwrap_or_default()
}

/// bkt.l clearChargedProjectiles
fn clear_charged(it: &mut Item) {
    if let Some(t) = it.tag.as_mut() {
        if t.has("ChargedProjectiles") {
            t.set("ChargedProjectiles", Tag::List(10, Vec::new()));
        }
    }
}

/// 탄약 칸: 왼손 · 주손 · 인벤토리 0..35
#[derive(Clone, Copy)]
enum Ammo {
    Off,
    Main(usize),
}

fn is_arrow(id: i16) -> bool {
    matches!(id, 262 | 439 | 440)
}

/// bfw.f(bmb) getProjectile — 손(왼손 먼저 · bmo.a(aqm, …))은 쇠뇌면 화살·폭죽(401), 인벤토리는 화살만. 크리에이티브면 없을 때 화살 (칸 없음)
fn find_ammo(srv: &Server, i: usize, crossbow: bool) -> Option<(Option<Ammo>, Item)> {
    let inv = &srv.players[i].inv;
    let held_ok = |it: &Item| is_arrow(it.id) || (crossbow && it.id == 401);
    if let Some(it) = inv.offhand.as_ref().filter(|it| held_ok(it)) {
        return Some((Some(Ammo::Off), it.clone()));
    }
    if let Some(it) = inv.main[inv.held].as_ref().filter(|it| held_ok(it)) {
        return Some((Some(Ammo::Main(inv.held)), it.clone()));
    }
    if let Some((k, it)) = inv.main.iter().enumerate().find_map(|(k, s)| s.as_ref().filter(|it| is_arrow(it.id)).map(|it| (k, it.clone()))) {
        return Some((Some(Ammo::Main(k)), it));
    }
    srv.players[i].creative().then(|| (None, Item::new(262, 1, 0)))
}

fn ammo_slot(srv: &mut Server, i: usize, a: Ammo) -> &mut Option<Item> {
    let inv = &mut srv.players[i].inv;
    match a {
        Ammo::Off => &mut inv.offhand,
        Ammo::Main(k) => &mut inv.main[k],
    }
}

/// bkt.a(aqm, bmb) tryLoadProjectiles + a(aqm, bmb, bmb, bool, bool) loadProjectile → 장전 목록 (실패면 None — 인벤토리는 그때까지 줄인 그대로, 정품과 같음)
fn load_projectiles(srv: &mut Server, i: usize, crossbow: &Item) -> Option<Vec<Item>> {
    let n = if ench(crossbow, "multishot", Some(MULTISHOT)) == 0 { 1 } else { 3 };
    let creative = srv.players[i].creative();
    let (slot, mut ammo) = match find_ammo(srv, i, true) {
        Some(v) => v,
        None => return None,
    };
    let mut copy = ammo.clone();
    let mut out = Vec::new();
    for k in 0..n {
        if k > 0 {
            ammo = copy.clone();
        }
        // (ammo.isEmpty() && creative) → 새 화살: find_ammo 가 이미 크리에이티브 화살을 돌려줌
        let extra = k > 0;
        let arrow_free = creative && is_arrow(ammo.id);
        let one = if !arrow_free && !creative && !extra {
            // ammo.split(1): 첫 번째는 칸에서 하나 줄임 (0 이면 bm.f removeItem)
            let mut one = ammo.clone();
            one.count = 1;
            if let Some(s) = slot {
                let cell = ammo_slot(srv, i, s);
                if let Some(c) = cell.as_mut() {
                    c.count -= 1;
                    if c.count <= 0 {
                        *cell = None;
                    }
                }
            }
            ammo.count -= 1;
            if k == 0 {
                copy = one.clone();
            }
            one
        } else {
            ammo.clone()
        };
        out.push(one);
    }
    Some(out)
}

/// bkt.use: 장전돼 있으면 쏘기 (performShooting(…, m(stack), 1.0)) + setCharged(false), 아니면 탄약이 있으면 쓰기 시작
fn crossbow_use(srv: &mut Server, i: usize, held: &Item) {
    if charged(held) {
        perform_shooting(srv, i);
        return;
    }
    if find_ammo(srv, i, true).is_some() {
        srv.players[i].using = Some(srv.tick);
        srv.players[i].v12.using_off = false;
        let eid = srv.players[i].eid;
        LOAD_SND.with(|m| m.borrow_mut().insert(eid, (false, false)));
    }
}

/// bkt.a(brx, aqm, aot, bmb, float, float) performShooting
fn perform_shooting(srv: &mut Server, i: usize) {
    let h = srv.players[i].inv.held;
    let Some(mut bow) = srv.players[i].inv.main[h].clone() else { return };
    let list = charged_list(&bow);
    let creative = srv.players[i].creative();
    // a(Random) getShotPitches: [1, a(b), a(!b)], a(f) = 1 / (rand × 0.5 + 1.8) + (f ? 0.63 : 0.43)
    let pitches = rng(|r| {
        let b = r.next_bool();
        let mut f = |hi: bool| 1.0 / (r.next_float() * 0.5 + 1.8) + if hi { 0.63 } else { 0.43 };
        let p1 = f(b);
        let p2 = f(!b);
        [1.0f32, p1, p2]
    });
    let fire_power = if list.first().is_some_and(|x| x.id == 401) { 1.6 } else { 3.15 };
    let mut broke = false;
    for (k, proj) in list.iter().enumerate().take(3) {
        let angle = [0.0f32, -10.0, 10.0][k];
        shoot_projectile(srv, i, &bow, proj, pitches[k], creative, fire_power, 1.0, angle);
        // bmb.a(firework ? 3 : 1, …) hurtAndBreak (크리에이티브는 안 닳음)
        if !creative && !broke {
            let n = if proj.id == 401 { 3 } else { 1 };
            broke = enchant::with_rng(|r| enchant::damage_item(&mut bow, n, false, r));
        }
    }
    // bkt.a(brx, aqm, bmb) onCrossbowShot → l(bmb) clearChargedProjectiles, 그다음 use 가 setCharged(false)
    if broke {
        srv.players[i].inv.main[h] = None;
    } else {
        clear_charged(&mut bow);
        set_charged(&mut bow, false);
        srv.players[i].inv.main[h] = Some(bow);
    }
    srv.send_inventory(i);
}

/// 1.16 눈 높이 (aqa.cG getEyeY): 웅크림 1.27 · 서기 1.62 (dbb Player 자세 — 수영·겉날개 0.4 는 서버가 자세를 몰라 미확인)
fn eye16(srv: &Server, i: usize) -> f64 {
    let p = &srv.players[i];
    p.y + if p.sneaking { 1.27f32 as f64 } else { 1.62f32 as f64 }
}

/// aqa.a(float, float) calculateViewVector (Mth.sin·cos 표)
fn view(pitch: f32, yaw: f32) -> (f32, f32, f32) {
    let f = pitch * 0.017453292;
    let f1 = -yaw * 0.017453292;
    let (f2, f3, f4, f5) = (mcos(f1), msin(f1), mcos(f), msin(f));
    (f3 * f4, -f5, f2 * f4)
}

/// d Quaternion(축, 도, true) 로 g Vector3f.transform
fn rotate(v: (f32, f32, f32), axis: (f32, f32, f32), deg: f32) -> (f32, f32, f32) {
    let a = deg.to_radians();
    let s = (a / 2.0).sin();
    let (qx, qy, qz, qw) = (axis.0 * s, axis.1 * s, axis.2 * s, (a / 2.0).cos());
    // q × (v, 0) × q⁻¹ — Vector3f.transform 의 Quaternion 곱 순서 그대로
    let (x, y, z) = v;
    // r = q * (x,y,z,0)
    let rw = -qx * x - qy * y - qz * z;
    let rx = qw * x + qy * z - qz * y;
    let ry = qw * y - qx * z + qz * x;
    let rz = qw * z + qx * y - qy * x;
    // r * conj(q)
    let (cx, cy, cz, cw) = (-qx, -qy, -qz, qw);
    let ox = rw * cx + rx * cw + ry * cz - rz * cy;
    let oy = rw * cy - rx * cz + ry * cw + rz * cx;
    let oz = rw * cz + rx * cy - ry * cx + rz * cw;
    (ox, oy, oz)
}

/// bgm Projectile.shoot (1.16): Vec3(x,y,z).normalize().add(가우스 × 0.0075 × 부정확 …).scale(속도), 그 방향으로 yRot·xRot
fn shoot16(a: &mut Arrow, x: f64, y: f64, z: f64, vel: f32, inacc: f32) {
    let l = (x * x + y * y + z * z).sqrt();
    let (mut x, mut y, mut z) = if l < 1.0e-4 { (0.0, 0.0, 0.0) } else { (x / l, y / l, z / l) };
    rng(|r| {
        x += r.next_gaussian() * 0.0075 * inacc as f64;
        y += r.next_gaussian() * 0.0075 * inacc as f64;
        z += r.next_gaussian() * 0.0075 * inacc as f64;
    });
    a.vx = x * vel as f64;
    a.vy = y * vel as f64;
    a.vz = z * vel as f64;
    let h = (a.vx * a.vx + a.vz * a.vz).sqrt();
    a.yaw = (a.vx.atan2(a.vz) * 57.2957763671875) as f32;
    a.pitch = (a.vy.atan2(h) * 57.2957763671875) as f32;
    a.prev_yaw = a.yaw;
    a.prev_pitch = a.pitch;
}

/// bkt.a(brx, aqm, aot, bmb, bmb, float, bool, float, float, float) shootProjectile
#[allow(clippy::too_many_arguments)]
fn shoot_projectile(srv: &mut Server, i: usize, bow: &Item, proj: &Item, pitch: f32, creative: bool, vel: f32, inacc: f32, angle: f32) {
    let (px, pz, yaw, xrot, eid) = {
        let p = &srv.players[i];
        (p.x, p.z, p.yaw, p.pitch, p.eid)
    };
    let eye = eye16(srv, i);
    // 플레이어: getUpVector(1) 축으로 angle 도 돌린 getViewVector(1)
    let up = view(xrot - 90.0, yaw);
    let dir = rotate(view(xrot, yaw), up, angle);
    if proj.id == 401 {
        // bgh(level, 폭죽, 쏜 쪽, x, eyeY − 0.15, z, shotAtAngle=true)
        let at = (px, eye - 0.15f32 as f64, pz);
        let seed = srv.rand() as i64;
        let id = crate::firework::launch_angled(srv, at, proj.clone(), seed, eid);
        let mut v = (dir.0 as f64, dir.1 as f64, dir.2 as f64);
        let l = (v.0 * v.0 + v.1 * v.1 + v.2 * v.2).sqrt();
        if l >= 1.0e-4 {
            v = (v.0 / l, v.1 / l, v.2 / l);
        }
        rng(|r| {
            v.0 = (v.0 + r.next_gaussian() * 0.0075 * inacc as f64) * vel as f64;
            v.1 = (v.1 + r.next_gaussian() * 0.0075 * inacc as f64) * vel as f64;
            v.2 = (v.2 + r.next_gaussian() * 0.0075 * inacc as f64) * vel as f64;
        });
        crate::firework::set_velocity(srv, id, v);
    } else {
        // bkt.a(brx, aqm, bmb, bmb) getArrow: bkc.a createArrow (bgb Arrow · bgr SpectralArrow — 눈 − 0.1), 플레이어면 치명, 소리 crossbow.hit, shotFromCrossbow, 관통(미구현)
        let mut a = blank(px, eye - 0.1f32 as f64, pz, yaw, xrot);
        a.shooter = Some(eid);
        a.shooter_player = true;
        a.pickup = 1;
        crate::v1122::arrow12::from_item(&mut a, proj);
        a.crit = true;
        a.crossbow = true;
        // 크리에이티브거나 옆 화살(angle ≠ 0)이면 CREATIVE_ONLY
        if creative || angle != 0.0 {
            a.pickup = 2;
        }
        shoot16(&mut a, dir.0 as f64, dir.1 as f64, dir.2 as f64, vel, inacc);
        spawn(srv, a);
    }
    let _ = bow;
    let (x, y, z) = (srv.players[i].x, srv.players[i].y, srv.players[i].z);
    sound(srv, "item.crossbow.shoot", x, y, z, 1.0, pitch);
}

/// bkt.a(brx, aqm, bmb, int) onUseTick (서버만): 진행 0.2 에 시작 소리(빠른 장전 1..3 또는 loading_start), 0.5 에 loading_middle (빠른 장전 0 일 때만), 0.5·1
pub fn use_tick(srv: &mut Server, i: usize, start: u64) {
    let Some(held) = srv.players[i].inv.held_item().cloned() else { return };
    if !is_crossbow(held.id) || charged(&held) {
        return;
    }
    // f = (e_ − 남은 틱) / 장전 틱 — 쓰기 시작 뒤 첫 틱이 0
    let used = (srv.tick - start) as i32 - 1;
    let f = used as f32 / charge_ticks(&held) as f32;
    let q = ench(&held, "quick_charge", Some(QUICK_CHARGE));
    let start_snd = match q {
        1 => "item.crossbow.quick_charge_1",
        2 => "item.crossbow.quick_charge_2",
        3 => "item.crossbow.quick_charge_3",
        _ => "item.crossbow.loading_start",
    };
    let eid = srv.players[i].eid;
    let (mut c, mut d) = LOAD_SND.with(|m| m.borrow().get(&eid).copied().unwrap_or((false, false)));
    let (x, y, z) = (srv.players[i].x, srv.players[i].y, srv.players[i].z);
    if f < 0.2 {
        c = false;
        d = false;
    }
    if f >= 0.2 && !c {
        c = true;
        sound(srv, start_snd, x, y, z, 0.5, 1.0);
    }
    if f >= 0.5 && q == 0 && !d {
        d = true;
        sound(srv, "item.crossbow.loading_middle", x, y, z, 0.5, 1.0);
    }
    LOAD_SND.with(|m| m.borrow_mut().insert(eid, (c, d)));
}

/// bkt.releaseUsing: 힘 = min(쓴 틱 / 장전 틱, 1) ≥ 1 이고 장전 안 됐고 tryLoadProjectiles 면 setCharged(true) + loading_end (1 · 1/(rand×0.5+1)+0.2)
fn crossbow_release(srv: &mut Server, i: usize, start: u64) {
    let h = srv.players[i].inv.held;
    let Some(held) = srv.players[i].inv.main[h].clone() else { return };
    let used = (srv.tick - start) as i32;
    let power = (used as f32 / charge_ticks(&held) as f32).min(1.0);
    if power < 1.0 || charged(&held) {
        return;
    }
    let Some(list) = load_projectiles(srv, i, &held) else {
        srv.send_inventory(i);
        return;
    };
    let mut bow = held;
    let t = bow.tag.get_or_insert_with(Compound::new);
    let mut l: Vec<Tag> = t.list("ChargedProjectiles").to_vec();
    for p in &list {
        if let Some(c) = save16(p) {
            l.push(Tag::Compound(c));
        }
    }
    t.set("ChargedProjectiles", Tag::List(10, l));
    set_charged(&mut bow, true);
    srv.players[i].inv.main[h] = Some(bow);
    let pitch = 1.0 / (rng(|r| r.next_float()) * 0.5 + 1.0) + 0.2;
    let (x, y, z) = (srv.players[i].x, srv.players[i].y, srv.players[i].z);
    sound(srv, "item.crossbow.loading_end", x, y, z, 1.0, pitch);
    srv.send_inventory(i);
}

// ───────── 삼지창 bnm / bgy ─────────

/// aqa.aF isInWaterOrRain — 몸 칸이 물이거나, 비가 오고 머리·발 칸에서 하늘이 보임 (서버 화살 wet 과 같은 하늘 높이 검사)
fn wet(srv: &Server, i: usize) -> bool {
    let p = &srv.players[i];
    if p.in_water {
        return true;
    }
    if !crate::weather::is_raining(srv) {
        return false;
    }
    let at = |y: f64| {
        let (x, y, z) = (p.x.floor() as i32, y.floor() as i32, p.z.floor() as i32);
        srv.world.chunks.get(&(x >> 4, z >> 4)).is_some_and(|c| y >= c.height[(((z & 15) << 4) | (x & 15)) as usize])
    };
    at(p.y) || at(p.y + 1.8)
}

fn max_damage(id: i16) -> i32 {
    crate::block::item(id as i32).map(|r| r.max_damage).unwrap_or(250)
}

/// bnm.use
fn trident_use(srv: &mut Server, i: usize, held: &Item) {
    if held.damage as i32 >= max_damage(held.id) - 1 {
        return;
    }
    if ench(held, "riptide", Some(RIPTIDE)) > 0 && !wet(srv, i) {
        return;
    }
    srv.players[i].using = Some(srv.tick);
    srv.players[i].v12.using_off = false;
}

/// bnm.releaseUsing
fn trident_release(srv: &mut Server, i: usize, start: u64) {
    let h = srv.players[i].inv.held;
    let Some(held) = srv.players[i].inv.main[h].clone() else { return };
    let used = (srv.tick - start) as i32;
    if used < 10 {
        return;
    }
    let riptide = ench(&held, "riptide", Some(RIPTIDE));
    if riptide > 0 && !wet(srv, i) {
        return;
    }
    let creative = srv.players[i].creative();
    // bmb.a(1, …) hurtAndBreak
    let mut it = held.clone();
    let broke = !creative && enchant::with_rng(|r| enchant::damage_item(&mut it, 1, false, r));
    let (x, y, z) = (srv.players[i].x, srv.players[i].y, srv.players[i].z);
    if riptide == 0 {
        // bgy(level, 플레이어, 손상 반영한 스택) · a(플레이어, xRot, yRot, 0, 2.5 + 급류 × 0.5, 1) shootFromRotation
        let (yaw, xrot, eid) = {
            let p = &srv.players[i];
            (p.yaw, p.pitch, p.eid)
        };
        let eye = eye16(srv, i);
        let mut a = blank(x, eye - 0.1f32 as f64, z, yaw, xrot);
        a.w = 0.5;
        a.h = 0.5;
        a.shooter = Some(eid);
        a.shooter_player = true;
        a.trident = true;
        a.damage = 8.0;
        a.pickup = if creative { 2 } else { 1 };
        a.loyalty = ench(&it, "loyalty", Some(LOYALTY));
        a.foil = it.tag.as_ref().is_some_and(|t| !t.list("ench").is_empty());
        let mut thrown = it.clone();
        thrown.count = 1;
        a.item = Some(thrown);
        let d = 0.017453292f32;
        let fx = -msin(yaw * d) * mcos(xrot * d);
        let fy = -msin(xrot * d);
        let fz = mcos(yaw * d) * mcos(xrot * d);
        shoot16(&mut a, fx as f64, fy as f64, fz as f64, 2.5 + riptide as f32 * 0.5, 1.0);
        // shootFromRotation: 쏜 쪽 속도를 더함 (땅이면 y 빼고)
        let pv = srv.players[i].vel;
        a.vx += pv.x;
        a.vz += pv.z;
        if !srv.players[i].on_ground {
            a.vy += pv.y;
        }
        let (ax, ay, az) = (a.x, a.y, a.z);
        spawn(srv, a);
        sound(srv, "item.trident.throw", ax, ay, az, 1.0, 1.0);
        if !creative {
            // bm.f(stack) removeItem
            srv.players[i].inv.main[h] = None;
        }
    } else {
        srv.players[i].inv.main[h] = if broke { None } else { Some(it) };
        let snd = match riptide {
            r if r >= 3 => "item.trident.riptide_3",
            2 => "item.trident.riptide_2",
            _ => "item.trident.riptide_1",
        };
        sound(srv, snd, x, y, z, 1.0, 1.0);
    }
    srv.send_inventory(i);
}

// ───────── 진입점 (items.rs · tick/mine.rs · tick/player.rs) ─────────

/// use_item 앞: 1.16 쇠뇌·삼지창이면 처리하고 true
pub fn use_item(srv: &mut Server, i: usize, held: &Item) -> bool {
    if is_crossbow(held.id) {
        crossbow_use(srv, i, held);
        return true;
    }
    if is_trident(held.id) {
        trident_use(srv, i, held);
        return true;
    }
    false
}

/// C07 5 (쓰기 놓음)
pub fn release(srv: &mut Server, i: usize) -> bool {
    let Some(start) = srv.players[i].using else { return false };
    let Some(id) = srv.players[i].inv.held_item().map(|h| h.id) else { return false };
    if is_crossbow(id) {
        crossbow_release(srv, i, start);
        return true;
    }
    if is_trident(id) {
        trident_release(srv, i, start);
        return true;
    }
    false
}

// ───────── 던진 삼지창 (bgy.j · a_ · h) — bow.rs step 이 부른다 ─────────

/// bgy.z isAcceptibleReturnOwner: 살아 있고 관전자가 아님
fn owner_ok(srv: &Server, eid: i32) -> Option<bool> {
    let p = srv.players.iter().find(|p| p.eid == eid && p.joined)?;
    Some(!p.dead && p.health > 0.0 && !p.spectator())
}

/// bgy.j() 앞부분. true = 이 틱에 사라짐
pub fn trident_pre(srv: &mut Server, a: &mut Arrow) -> bool {
    if a.in_ground && a.life > 4 {
        a.dealt = true;
    }
    if !(a.dealt || a.nophys) {
        return false;
    }
    let Some(owner) = a.shooter else { return false };
    let Some(ok) = owner_ok(srv, owner) else { return false };
    if a.loyalty > 0 && !ok {
        if a.pickup == 1 {
            if let Some(it) = a.item.clone() {
                // spawnAtLocation(아이템, 0.1)
                crate::entity::spawn_item_delay(srv, a.x, a.y + 0.1f32 as f64, a.z, it, 10);
            }
        }
        a.removed = true;
        destroy(srv, a.eid);
        return true;
    }
    if a.loyalty > 0 {
        if !a.nophys {
            // bga.o(true) setNoPhysics → 깃발 2 가 바뀌어 메타가 나간다 (정품 SynchedEntityData 더럽힘 → ServerEntity.sendDirtyEntityData)
            let mut m = crate::proto::Out::id(0x1C);
            m.varint(a.eid).u8(16).i8(a.crit as i8 | 2).u8(0x7F);
            srv.broadcast(m);
        }
        a.nophys = true;
        a.in_ground = false;
        let p = srv.players.iter().find(|p| p.eid == owner).unwrap();
        let eye = p.y + if p.sneaking { 1.27f32 as f64 } else { 1.62f32 as f64 };
        let (dx, dy, dz) = (p.x - a.x, eye - a.y, p.z - a.z);
        a.y += dy * 0.015 * a.loyalty as f64;
        let l = (dx * dx + dy * dy + dz * dz).sqrt();
        let (nx, ny, nz) = if l < 1.0e-4 { (0.0, 0.0, 0.0) } else { (dx / l, dy / l, dz / l) };
        let k = 0.05 * a.loyalty as f64;
        a.vx = a.vx * 0.95 + nx * k;
        a.vy = a.vy * 0.95 + ny * k;
        a.vz = a.vz * 0.95 + nz * k;
        if a.ret_ticks == 0 {
            sound(srv, "item.trident.return", a.x, a.y, a.z, 10.0, 1.0);
        }
        a.ret_ticks += 1;
    }
    false
}

/// 물 생물 (aqq.e WATER) — 찌르기(bpu.a(bmb, aqq)) 덤 2.5 × 레벨
fn water_mob(k: crate::mob::Kind) -> bool {
    use crate::mob::m16::N16;
    use crate::mob::Kind;
    matches!(k, Kind::Squid | Kind::Guardian | Kind::M16(N16::Cod | N16::Salmon | N16::Pufferfish | N16::TropicalFish | N16::Dolphin | N16::Turtle))
}

/// bgy.a(dck) 피해 8 + 찌르기 (물 생물). 엘더 가디언도 Guardian 종류
pub fn trident_damage(srv: &Server, a: &Arrow, target_mob: Option<i32>) -> i32 {
    let mut f = 8.0f32;
    if let (Some(it), Some(e)) = (&a.item, target_mob) {
        if srv.mobs.list.iter().any(|m| m.eid == e && water_mob(m.kind)) {
            f += ench(it, "impaling", Some(IMPALING)) as f32 * 2.5;
        }
    }
    f as i32
}

/// bgy.a(dck) 끝: 집전 — 천둥이고 하늘이 보이면 맞은 엔티티 자리에 번개, 소리 trident.thunder 5
pub fn channeling(srv: &mut Server, a: &Arrow, at: (f64, f64, f64)) -> Option<(&'static str, f32)> {
    let it = a.item.as_ref()?;
    if !crate::weather::is_thundering(srv) || ench(it, "channeling", Some(CHANNELING)) == 0 {
        return None;
    }
    let (x, y, z) = (at.0.floor() as i32, at.1.floor() as i32, at.2.floor() as i32);
    if !crate::randtick::can_see_sky(srv, x, y, z) {
        return None;
    }
    crate::lightning::spawn(srv, x as f64 + 0.5, y as f64, z as f64 + 0.5);
    Some(("item.trident.thunder", 5.0))
}

/// bgy.a_ + bga.a_ playerTouch: (박힘 또는 물리 없음) · 흔들림 0 — 주인(또는 주인 없음)만. ALLOWED 면 칸에 넣어야 줍고,
/// CREATIVE_ONLY 는 크리에이티브만, 물리 없음(충성 귀환) 이면 주인은 늘
pub fn trident_pick(srv: &Server, a: &Arrow, i: usize) -> Option<bool> {
    let p = &srv.players[i];
    if a.shooter.is_some_and(|o| srv.players.iter().any(|q| q.eid == o) && o != p.eid) {
        return None;
    }
    let owner = a.shooter == Some(p.eid);
    Some(a.pickup == 1 || (a.pickup == 2 && p.creative()) || (a.nophys && owner))
}

/// ---- bug1165 ---- 정품 1.16.5 bkt CrossbowItem · bnm TridentItem 서버 흐름 시험: /give(1.16 명령 나무) → 쓰기 시작(C08) → 틱 → 놓음(C07 5) → 발사체.
/// 손에 든 「쓰는 중」 상태·장전 깃발·화살 소모·발사체 생성까지 (클라 입력 경로는 헤드리스 --test weap16 이 확인)
#[cfg(test)]
mod tests {
    use super::*;
    use crate::ver::{set_current, SrvVer};

    fn srv16() -> (Server, usize) {
        set_current(SrvVer::V1_16_5);
        let mut s = crate::server::test_server("r16", 2);
        s.props.ver = SrvVer::V1_16_5;
        let (conn, rx) = crate::conn::Conn::test();
        std::mem::forget(rx);
        let mut p = crate::player::Player::new(1, "p1".into(), 1, conn);
        p.joined = true;
        p.y = 5.0;
        p.on_ground = true;
        s.players.push(p);
        (s, 0)
    }

    fn give(s: &mut Server, what: &str) {
        let o = crate::cmd::run_at(s, None, &format!("give p1 {what}"), (0.5, 5.0, 0.5));
        assert!(o.iter().any(|l| l.contains("commands.give.success")), "/give {what}: {o:?}");
    }

    fn arrows() -> Vec<(bool, bool, Option<i32>, i32)> {
        super::super::ARROWS.with(|v| v.borrow().iter().map(|a| (a.crossbow, a.trident, a.item.as_ref().map(|i| i.id as i32), a.loyalty as i32)).collect())
    }

    fn hold(s: &mut Server, i: usize, pred: fn(i16) -> bool) {
        let k = (0..9).find(|&k| s.players[i].inv.main[k].as_ref().is_some_and(|it| pred(it.id))).expect("핫바에 없음");
        s.players[i].inv.held = k;
    }

    fn arrow_count(s: &Server, i: usize) -> i32 {
        s.players[i].inv.main.iter().flatten().filter(|it| it.id == 262).map(|it| it.count as i32).sum()
    }

    #[test]
    fn 쇠뇌_장전_발사() {
        let (mut s, i) = srv16();
        give(&mut s, "minecraft:crossbow");
        give(&mut s, "minecraft:arrow 3");
        hold(&mut s, i, is_crossbow);
        let held = s.players[i].inv.held_item().cloned().unwrap();
        assert!(use_item(&mut s, i, &held));
        assert!(s.players[i].using.is_some(), "쓰기 시작 안 됨");
        // 24 틱이면 아직 (힘 < 1) — 정품 bkt.a(f(25)) 25 틱
        s.tick += 24;
        assert!(release(&mut s, i));
        assert!(!charged(s.players[i].inv.held_item().unwrap()), "24 틱에 장전됨");
        let held = s.players[i].inv.held_item().cloned().unwrap();
        use_item(&mut s, i, &held);
        s.tick += 25;
        release(&mut s, i);
        assert!(charged(s.players[i].inv.held_item().unwrap()), "25 틱에 장전 안 됨");
        assert_eq!(arrow_count(&s, i), 2, "화살 하나 소모");
        let before = arrows().len();
        let held = s.players[i].inv.held_item().cloned().unwrap();
        use_item(&mut s, i, &held);
        let after = arrows();
        assert_eq!(after.len(), before + 1, "쏜 화살 없음");
        assert!(after.last().unwrap().0, "crossbow 깃발 (bga.a(true) setShotFromCrossbow)");
        assert!(!charged(s.players[i].inv.held_item().unwrap()), "쏜 뒤에도 장전 상태");
        assert_eq!(s.players[i].inv.held_item().unwrap().damage, 1, "내구도 1");
        set_current(SrvVer::V1_8_9);
    }

    #[test]
    fn 삼지창_던짐() {
        let (mut s, i) = srv16();
        give(&mut s, "minecraft:trident");
        hold(&mut s, i, is_trident);
        let id = s.players[i].inv.held_item().unwrap().id as i32;
        let held = s.players[i].inv.held_item().cloned().unwrap();
        assert!(use_item(&mut s, i, &held));
        // 9 틱이면 안 던짐 (bnm.releaseUsing: i < 10 이면 끝)
        s.tick += 9;
        release(&mut s, i);
        assert!(s.players[i].inv.held_item().is_some());
        let before = arrows().len();
        let held = s.players[i].inv.held_item().cloned().unwrap();
        use_item(&mut s, i, &held);
        s.tick += 10;
        release(&mut s, i);
        let after = arrows();
        assert_eq!(after.len(), before + 1, "던진 삼지창 없음");
        let last = after.last().unwrap();
        assert!(last.1, "trident 아님");
        assert_eq!(last.2, Some(id), "주울 물건 = 삼지창");
        assert!(s.players[i].inv.held_item().is_none(), "서바이벌인데 손에 남음 (bnm: d(bmb) removeItem)");
        set_current(SrvVer::V1_8_9);
    }

    /// 1.16 명령 {Enchantments:[{id:"minecraft:loyalty",lvl:3s}]} → 서버 안 ench 65 → 던진 삼지창 충성 3 (bgy.ag LOYALTY = EnchantmentHelper.getLoyalty)
    #[test]
    fn 삼지창_충성_give() {
        let (mut s, i) = srv16();
        give(&mut s, "minecraft:trident{Enchantments:[{id:\"minecraft:loyalty\",lvl:3s}]}");
        hold(&mut s, i, is_trident);
        let held = s.players[i].inv.held_item().cloned().unwrap();
        assert_eq!(ench(&held, "loyalty", Some(LOYALTY)), 3, "{:?}", held.tag);
        use_item(&mut s, i, &held);
        s.tick += 12;
        release(&mut s, i);
        assert_eq!(arrows().last().unwrap().3, 3, "던진 삼지창 충성");
        // 다른 1.16 꼴 태그도 같은 변환: 다이아 칼 날카로움 (ench 16)
        give(&mut s, "minecraft:diamond_sword{Enchantments:[{id:\"minecraft:sharpness\",lvl:2s}],Damage:5}");
        let sw = s.players[i].inv.main.iter().flatten().find(|it| it.id == 276).cloned().unwrap();
        assert_eq!(sw.damage, 5, "Damage → 손상값");
        assert_eq!(crate::enchant::level(Some(&sw), 16), 2, "{:?}", sw.tag);
        set_current(SrvVer::V1_8_9);
    }
}
