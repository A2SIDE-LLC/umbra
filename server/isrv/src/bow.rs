//! 활·화살 (정품 yt ItemBow.a onPlayerStoppedUsing, wq EntityArrow t_ onUpdate / d(wn) onCollideWithPlayer / b·a(dn) 저장,
//! wa.a(pr, float) EntitySkeleton.attackEntityWithRangedAttack).
//! 화살은 몹 목록과 따로 여기 스레드 로컬에 둔다 (eid 0x5000_0000 부터).
//! S0E 종류 60 (데이터 = 쏜 eid + 1, 속도 포함), 붙은 뒤 S18 자리, 맞으면 S13, 주우면 S0D.
//! 엔티티 맞히기는 정품 순서 그대로: 화살 상자 + 이동 + 1 로 후보 (플레이어·몹), 상자 0.3 넓혀 선분이 닿는 가장 가까운 것,
//! 쏜 쪽은 공중 5틱 동안 제외, 크리에이티브 플레이어면 이번 틱 맞힘 전체 취소 (블록 박힘도 없음).
//! 정품과 다른 점은 docs/lanes/rs-arrow.md: 회전값 표준 atan2 (ns.b 와 마지막 자리), 선택 상자 숫자 하나 (울타리 이어짐 등 미확인),
//! 플레이어 속도를 서버가 몰라 넉백은 정품 motion/2 를 0 으로 본다, 떨어지는 블록·광산 수레 같은 다른 엔티티는 후보에 없음.

use crate::enchant::{self, FLAME, INFINITY, POWER, PUNCH};
use crate::jrand::JRandom;
use crate::proto::{Item, Out};
use crate::server::Server;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::OnceLock;

pub struct Arrow {
    pub eid: i32,
    pub uuid: u128,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub vx: f64,
    pub vy: f64,
    pub vz: f64,
    pub yaw: f32,
    pub pitch: f32,
    pub prev_yaw: f32,
    pub prev_pitch: f32,
    pub shooter: Option<i32>,
    /// 쏜 쪽이 플레이어 / 몹이면 그 종류 (피해 출처·죽음 메시지·크리퍼 음반)
    pub shooter_player: bool,
    pub shooter_kind: Option<crate::mob::Kind>,
    /// 몸 크기 (pk.a(w, h)). 몹이 쏜 화살은 정품 wq(adm, pr, pr, float, float) 생성자가 setSize 를 안 불러 기본 0.6×1.8
    pub w: f32,
    pub h: f32,
    /// wq.a: 0 못 주움, 1 주움, 2 크리에이티브만
    pub pickup: i32,
    pub damage: f64,
    pub punch: i32,
    /// ---- isrv12 ---- 1.12 afa EntityTippedArrow 의 사용자 효과 (스트레이 ado.a(float): vb.b 느림 600). 맞으면 그대로 넣음 (afa.a(vp))
    pub effects: Vec<crate::potion::Effect>,
    pub crit: bool,
    /// pk.i 불 (틱). 0 보다 크면 메타 0 깃발 1 (불붙은 화살)
    pub fire: i32,
    pub burn_sent: bool,
    pub in_ground: bool,
    pub tile: (i32, i32, i32),
    pub in_state: u16,
    pub shake: i32,
    pub life: i32,
    pub air_ticks: i32,
    pub removed: bool,
    /// 읽은 NBT 의 나머지 (모르는 칸 보존)
    pub extra: crate::nbt::Compound,
}

thread_local! {
    static ARROWS: RefCell<Vec<Arrow>> = const { RefCell::new(Vec::new()) };
    /// 플레이어 eid → (꽂힌 화살 수 pr.bv, 빠지기 타이머 pr.at)
    static STUCK: RefCell<HashMap<i32, (i32, i32)>> = RefCell::new(HashMap::new());
    static NEXT: RefCell<i32> = const { RefCell::new(0x5000_0000) };
    static RNG: RefCell<JRandom> = RefCell::new(JRandom::new(crate::level::now_ms() as i64 ^ 0x0B0E));
}

fn rng<R>(f: impl FnOnce(&mut JRandom) -> R) -> R {
    RNG.with(|r| f(&mut r.borrow_mut()))
}

/// ns.a / ns.b MathHelper.sin / cos (65536 표)
fn table() -> &'static [f32] {
    static T: OnceLock<Vec<f32>> = OnceLock::new();
    T.get_or_init(|| (0..65536).map(|k| (k as f64 * std::f64::consts::PI * 2.0 / 65536.0).sin() as f32).collect())
}
pub fn msin(f: f32) -> f32 {
    table()[((f * 10430.378) as i32 & 65535) as usize]
}
pub fn mcos(f: f32) -> f32 {
    table()[((f * 10430.378 + 16384.0) as i32 & 65535) as usize]
}

pub fn count() -> usize {
    ARROWS.with(|a| a.borrow().len())
}

/// 시험용: (eid, 땅에 박힘, x, y, z)
pub fn list() -> Vec<(i32, bool, f64, f64, f64)> {
    ARROWS.with(|a| a.borrow().iter().map(|r| (r.eid, r.in_ground, r.x, r.y, r.z)).collect())
}

pub fn holding_bow(srv: &Server, i: usize) -> bool {
    srv.players[i].inv.held_item().is_some_and(|h| h.id == 261)
}

fn has_arrow(srv: &Server, i: usize) -> bool {
    srv.players[i].inv.main.iter().flatten().any(|s| s.id == 262)
}

/// yt.a(zx, adm, wn) onItemRightClick: 크리에이티브 또는 화살이 있으면 당기기 시작
pub fn can_draw(srv: &Server, i: usize, held: &Item) -> bool {
    held.id == 261 && (srv.players[i].creative() || enchant::level(Some(held), INFINITY) > 0 || has_arrow(srv, i))
}

/// C07 5 (활 놓기): yt.a(zx, adm, wn, int)
pub fn release(srv: &mut Server, i: usize) {
    let Some(start) = srv.players[i].using else { return };
    let Some(bow) = srv.players[i].inv.held_item().cloned().filter(|h| h.id == 261) else { return };
    let creative = srv.players[i].creative();
    let free = creative || enchant::level(Some(&bow), INFINITY) > 0;
    if !free && !has_arrow(srv, i) {
        return;
    }
    // 당긴 틱 = 72000 - 남은 틱
    let drawn = (srv.tick - start) as i32;
    let mut f = drawn as f32 / 20.0;
    f = (f * f + f * 2.0) / 3.0;
    if (f as f64) < 0.1 {
        return;
    }
    if f > 1.0 {
        f = 1.0;
    }
    let mut a = new_arrow(srv, i, f * 2.0);
    if f == 1.0 {
        a.crit = true;
    }
    let pw = enchant::level(Some(&bow), POWER);
    if pw > 0 {
        a.damage += pw as f64 * 0.5 + 0.5;
    }
    let pu = enchant::level(Some(&bow), PUNCH);
    if pu > 0 {
        a.punch = pu;
    }
    if enchant::level(Some(&bow), FLAME) > 0 {
        // pk.e(100): 100 초 = 2000 틱
        a.fire = 100 * 20;
    }
    // zx.a(1, pr) 활 닳기
    if !creative {
        let h = srv.players[i].inv.held;
        let broke = {
            let it = srv.players[i].inv.main[h].as_mut().unwrap();
            enchant::with_rng(|r| enchant::damage_item(it, 1, false, r))
        };
        if broke {
            srv.players[i].inv.main[h] = None;
        }
    }
    let (px, py, pz) = (srv.players[i].x, srv.players[i].y, srv.players[i].z);
    let pitch = 1.0 / (srv.randf() * 0.4 + 1.2) + f * 0.5;
    sound(srv, "random.bow", px, py, pz, 1.0, pitch);
    if free {
        a.pickup = 2;
    } else {
        // wm.a(zw) consumeInventoryItem: 처음 칸부터 하나
        let p = &mut srv.players[i];
        if let Some(k) = p.inv.main.iter().position(|s| s.as_ref().is_some_and(|s| s.id == 262)) {
            let s = p.inv.main[k].as_mut().unwrap();
            s.count -= 1;
            if s.count <= 0 {
                p.inv.main[k] = None;
            }
        }
    }
    srv.send_inventory(i);
    spawn(srv, a);
}

/// wq(adm, pr, float) 생성자: 눈 높이, 옆으로 0.16, 0.1 아래, 바라보는 쪽 → c(…, 세기×1.5, 1.0)
fn new_arrow(srv: &Server, i: usize, vel: f32) -> Arrow {
    let p = &srv.players[i];
    let (yaw, pitch) = (p.yaw, p.pitch);
    let eye = if p.sneaking { 1.54 } else { 1.62 };
    let r = yaw / 180.0 * std::f32::consts::PI;
    let q = pitch / 180.0 * std::f32::consts::PI;
    let x = p.x - (mcos(r) * 0.16) as f64;
    let y = p.y + eye as f64 - 0.1f32 as f64;
    let z = p.z - (msin(r) * 0.16) as f64;
    let vx = (-msin(r) * mcos(q)) as f64;
    let vz = (mcos(r) * mcos(q)) as f64;
    let vy = (-msin(q)) as f64;
    let mut a = blank(x, y, z, yaw, pitch);
    a.shooter = Some(p.eid);
    a.shooter_player = true;
    a.pickup = 1;
    heading(&mut a, vx, vy, vz, vel * 1.5, 1.0);
    a
}

/// 디스펜서 화살 (kb ka + wq(adm,x,y,z), pickup 1, 세기 1.1, 흔들림 6)
pub fn dispense_arrow(srv: &mut Server, x: f64, y: f64, z: f64, dx: f64, dy: f64, dz: f64) {
    let mut a = blank(x, y, z, 0.0, 0.0);
    a.pickup = 1;
    heading(&mut a, dx, dy, dz, 1.1, 6.0);
    spawn(srv, a);
}

/// wq.c(double, double, double, float, float) setThrowableHeading
fn heading(a: &mut Arrow, x: f64, y: f64, z: f64, vel: f32, inacc: f32) {
    let l = (x * x + y * y + z * z).sqrt() as f32 as f64;
    let (mut x, mut y, mut z) = (x / l, y / l, z / l);
    rng(|r| {
        x += r.next_gaussian() * if r.next_bool() { -1.0 } else { 1.0 } * 0.0075f32 as f64 * inacc as f64;
        y += r.next_gaussian() * if r.next_bool() { -1.0 } else { 1.0 } * 0.0075f32 as f64 * inacc as f64;
        z += r.next_gaussian() * if r.next_bool() { -1.0 } else { 1.0 } * 0.0075f32 as f64 * inacc as f64;
    });
    x *= vel as f64;
    y *= vel as f64;
    z *= vel as f64;
    a.vx = x;
    a.vy = y;
    a.vz = z;
    let h = (x * x + z * z).sqrt() as f32;
    a.yaw = (x.atan2(z) * 180.0 / std::f64::consts::PI) as f32;
    a.pitch = (y.atan2(h as f64) * 180.0 / std::f64::consts::PI) as f32;
    a.prev_yaw = a.yaw;
    a.prev_pitch = a.pitch;
    a.life = 0;
}

fn next_eid() -> i32 {
    NEXT.with(|n| {
        let mut n = n.borrow_mut();
        *n += 1;
        *n
    })
}

/// 빈 화살 (wq(adm) 생성자: 0.5×0.5, 피해 2.0, 못 주움)
fn blank(x: f64, y: f64, z: f64, yaw: f32, pitch: f32) -> Arrow {
    let uuid = rng(|r| ((r.next_int() as u32 as u128) << 96) | ((r.next_int() as u32 as u128) << 64) | ((r.next_int() as u32 as u128) << 32) | r.next_int() as u32 as u128);
    Arrow {
        eid: next_eid(),
        uuid,
        x,
        y,
        z,
        vx: 0.0,
        vy: 0.0,
        vz: 0.0,
        yaw,
        pitch,
        prev_yaw: yaw,
        prev_pitch: pitch,
        shooter: None,
        shooter_player: false,
        shooter_kind: None,
        w: 0.5,
        h: 0.5,
        pickup: 0,
        damage: 2.0,
        punch: 0,
        effects: Vec::new(),
        crit: false,
        fire: 0,
        burn_sent: false,
        in_ground: false,
        tile: (-1, -1, -1),
        in_state: 0,
        shake: 0,
        life: 0,
        air_ticks: 0,
        removed: false,
        extra: crate::nbt::Compound::new(),
    }
}

/// 몹 화살 (Mobs.hooks.shoot_arrow): wa.a(pr, float) attackEntityWithRangedAttack
/// = wq(adm, 쏜 몹, 대상, 1.6, 14 − 난이도×4) → 피해 force×2 + 가우스×0.25 + 난이도×0.11 → 힘·밀치기·화염(또는 위더 스켈레톤) → random.bow
pub fn mob_shoot(srv: &mut Server, by: i32, target: i32, force: f32) {
    let Some(mi) = srv.mobs.list.iter().position(|m| m.eid == by && !m.removed) else { return };
    if srv.mobs.list[mi].kind == crate::mob::Kind::SnowGolem {
        snowball::golem_throw(srv, by, target);
        return;
    }
    // 대상: 위치와 상자 아래·높이 (wq 생성자는 대상.aR().b + 대상.K / 3)
    let t = if let Some(p) = srv.players.iter().find(|p| p.eid == target && p.joined) {
        (p.x, p.y, p.z, 1.8f32)
    } else if let Some(m) = srv.mobs.list.iter().find(|m| m.eid == target && !m.removed) {
        (m.b.pos.x, m.b.bb.min.y, m.b.pos.z, m.b.height)
    } else {
        return;
    };
    let difficulty = srv.level.difficulty() as i32;
    let m = &srv.mobs.list[mi];
    let (sx, sy, sz) = (m.b.pos.x, m.b.pos.y, m.b.pos.z);
    let eye = m.eye_height();
    let held = m.equipment[0].clone();
    let wither = matches!(m.x, crate::mob::Extra::Skeleton { kind: crate::mob::SkeletonKind::Wither, .. });
    let stray = matches!(m.x, crate::mob::Extra::Skeleton { kind: crate::mob::SkeletonKind::Stray, .. });
    let kind = m.kind;
    // wq(adm, pr, pr, float, float)
    let y = sy + eye as f64 - 0.1f32 as f64;
    let dx = t.0 - sx;
    let dy = t.1 + (t.3 / 3.0) as f64 - y;
    let dz = t.2 - sz;
    let h = (dx * dx + dz * dz).sqrt() as f32 as f64;
    if h < 1.0e-7 {
        // 정품은 자리를 정하지 않은 채 (0,0,0) 에 속도 0 으로 넣는다 — 의미 없어 쏘지 않음 (정품과 다른 점)
        return;
    }
    let yaw = ((dz.atan2(dx) * 180.0 / std::f64::consts::PI) as f32) - 90.0;
    let pitch = (-(dy.atan2(h) * 180.0 / std::f64::consts::PI)) as f32;
    let mut a = blank(sx + dx / h, y, sz + dz / h, yaw, pitch);
    a.w = 0.6;
    a.h = 1.8;
    a.shooter = Some(by);
    a.shooter_kind = Some(kind);
    let f = (h * 0.2f32 as f64) as f32;
    heading(&mut a, dx, dy + f as f64, dz, 1.6, (14 - difficulty * 4) as f32);
    let m = &mut srv.mobs.list[mi];
    a.damage = (force * 2.0) as f64 + (m.rng.next_gaussian() * 0.25 + (difficulty as f32 * 0.11f32) as f64);
    let pw = enchant::level(held.as_ref(), POWER);
    if pw > 0 {
        a.damage += pw as f64 * 0.5 + 0.5;
    }
    let pu = enchant::level(held.as_ref(), PUNCH);
    if pu > 0 {
        a.punch = pu;
    }
    if enchant::level(held.as_ref(), FLAME) > 0 || wither {
        a.fire = 100 * 20;
    }
    if stray {
        a.effects.push(crate::potion::Effect { id: 2, amp: 0, dur: 600, ambient: false, particles: true });
    }
    let pitch = 1.0 / (m.rng.next_float() * 0.4 + 0.8);
    crate::mob::sound(srv, "random.bow", sx, sy, sz, 1.0, pitch);
    spawn(srv, a);
}

fn spawn_packets(a: &Arrow) -> Vec<Out> {
    let mut o = Out::id(0x0E);
    let data = a.shooter.map(|s| s + 1).unwrap_or(1);
    let ang = |f: f32| (f * 256.0 / 360.0) as i32 as i8;
    o.varint(a.eid).u8(60).i32((a.x * 32.0).floor() as i32).i32((a.y * 32.0).floor() as i32).i32((a.z * 32.0).floor() as i32).i8(ang(a.pitch)).i8(ang(a.yaw)).i32(data);
    let v = |x: f64| (x.clamp(-3.9, 3.9) * 8000.0) as i16;
    o.i16(v(a.vx)).i16(v(a.vy)).i16(v(a.vz));
    let mut out = vec![o];
    if a.crit || a.fire > 0 {
        // S1C 0 (byte) 깃발 1 = 불, 16 (byte) = 1 치명 (꼬리 반짝임)
        let mut m = Out::id(0x1C);
        m.varint(a.eid).u8(0).i8((a.fire > 0) as i8).u8(16).i8(a.crit as i8).u8(0x7F);
        out.push(m);
    }
    out
}

fn spawn(srv: &mut Server, a: Arrow) {
    for o in spawn_packets(&a) {
        srv.broadcast(o);
    }
    ARROWS.with(|v| v.borrow_mut().push(a));
}

pub fn send_all_to(srv: &Server, i: usize) {
    snowball::send_all_to(srv, i);
    ARROWS.with(|v| {
        for a in v.borrow().iter() {
            for o in spawn_packets(a) {
                srv.players[i].conn.send(o);
            }
        }
    });
    STUCK.with(|s| {
        for (&eid, &(n, _)) in s.borrow().iter() {
            if n > 0 && srv.players.iter().any(|p| p.eid == eid) {
                srv.players[i].conn.send(stuck_packet(eid, n));
            }
        }
    });
}

/// S1C 9 (byte) 꽂힌 화살 수 (pr.o(int))
fn stuck_packet(eid: i32, n: i32) -> Out {
    let mut m = Out::id(0x1C);
    m.varint(eid).u8(9).i8(n as i8).u8(0x7F);
    m
}

/// 플레이어 꽂힌 화살 (시험용)
pub fn stuck_arrows(eid: i32) -> i32 {
    STUCK.with(|s| s.borrow().get(&eid).map(|v| v.0).unwrap_or(0))
}

fn add_stuck(srv: &Server, eid: i32) {
    let n = STUCK.with(|s| {
        let mut s = s.borrow_mut();
        let e = s.entry(eid).or_insert((0, 0));
        e.0 = (e.0 + 1).min(127);
        e.0
    });
    srv.broadcast(stuck_packet(eid, n));
}

/// pr.t_ 의 꽂힌 화살 줄이기 (플레이어): 20×(30−개수) 틱마다 하나. 죽거나 나간 사람은 지운다
fn tick_stuck(srv: &Server) {
    let changed: Vec<(i32, i32)> = STUCK.with(|s| {
        let mut s = s.borrow_mut();
        let mut out = Vec::new();
        s.retain(|eid, v| {
            let Some(p) = srv.players.iter().find(|p| p.eid == *eid) else { return false };
            if p.dead {
                return false;
            }
            if v.0 > 0 {
                if v.1 <= 0 {
                    v.1 = 20 * (30 - v.0);
                }
                v.1 -= 1;
                if v.1 <= 0 {
                    v.0 -= 1;
                    out.push((*eid, v.0));
                }
            }
            v.0 > 0
        });
        out
    });
    for (eid, n) in changed {
        srv.broadcast(stuck_packet(eid, n));
    }
}

fn sound(srv: &Server, name: &str, x: f64, y: f64, z: f64, vol: f32, pitch: f32) {
    let mut s = Out::id(0x29);
    s.string(name).i32((x * 8.0) as i32).i32((y * 8.0) as i32).i32((z * 8.0) as i32).f32(vol).u8(((pitch * 63.0) as i32).clamp(0, 255) as u8);
    srv.broadcast(s);
}

// ───────── 블록 맞히기 (adm.a(aui, aui, false, true, false) rayTraceBlocks) ─────────

fn bounds() -> &'static HashMap<u16, [f64; 6]> {
    static B: OnceLock<HashMap<u16, [f64; 6]>> = OnceLock::new();
    B.get_or_init(|| {
        let m: HashMap<String, [f64; 6]> = serde_json::from_str(include_str!("../../../data/bounds189.json")).expect("bounds189.json");
        m.into_iter().map(|(k, v)| (k.parse().unwrap(), v)).collect()
    })
}

/// 충돌 상자가 있는 상태 (data/phys189.json states.boxes 가 비지 않음) — ignoreBlockWithoutBoundingBox
fn has_collision(state: u16) -> bool {
    static C: OnceLock<HashMap<u16, bool>> = OnceLock::new();
    let m = C.get_or_init(|| {
        let v: serde_json::Value = serde_json::from_str(include_str!("../../../data/phys189.json")).expect("phys189.json");
        v["states"].as_array().unwrap().iter().map(|s| (s["raw"].as_u64().unwrap() as u16, !s["boxes"].as_array().unwrap().is_empty())).collect()
    });
    match m.get(&state) {
        Some(b) => *b,
        None => crate::block::row(state >> 4).blocks_move,
    }
}

/// afh.a(alz, boolean) canCollideCheck: 액체는 stopOnLiquid 일 때만 (화살은 false)
fn can_collide(state: u16) -> bool {
    let r = crate::block::row(state >> 4);
    state >> 4 != 0 && !r.liquid
}

/// 선분 a→b 와 블록 상자. 맞으면 (t, 맞은 자리)
fn clip(p: (i32, i32, i32), state: u16, a: (f64, f64, f64), b: (f64, f64, f64)) -> Option<(f64, f64, f64)> {
    let bb = bounds().get(&state).copied().unwrap_or([0.0, 0.0, 0.0, 1.0, 1.0, 1.0]);
    let (x0, y0, z0) = (p.0 as f64 + bb[0], p.1 as f64 + bb[1], p.2 as f64 + bb[2]);
    let (x1, y1, z1) = (p.0 as f64 + bb[3], p.1 as f64 + bb[4], p.2 as f64 + bb[5]);
    aabb_clip((x0, y0, z0, x1, y1, z1), a, b)
}

/// aug.a(aui, aui) calculateIntercept: 6 면 가운데 가장 가까운 것
pub(crate) fn aabb_clip(bb: (f64, f64, f64, f64, f64, f64), a: (f64, f64, f64), b: (f64, f64, f64)) -> Option<(f64, f64, f64)> {
    let (x0, y0, z0, x1, y1, z1) = bb;
    let d = (b.0 - a.0, b.1 - a.1, b.2 - a.2);
    let at = |t: f64| (a.0 + d.0 * t, a.1 + d.1 * t, a.2 + d.2 * t);
    let mut best: Option<(f64, (f64, f64, f64))> = None;
    let mut try_t = |t: f64, ok: &dyn Fn((f64, f64, f64)) -> bool| {
        if !(0.0..=1.0).contains(&t) {
            return;
        }
        let q = at(t);
        if ok(q) && best.is_none_or(|(bt, _)| t < bt) {
            best = Some((t, q));
        }
    };
    let iy = |q: (f64, f64, f64)| q.1 >= y0 && q.1 <= y1 && q.2 >= z0 && q.2 <= z1;
    let ix = |q: (f64, f64, f64)| q.0 >= x0 && q.0 <= x1 && q.2 >= z0 && q.2 <= z1;
    let iz = |q: (f64, f64, f64)| q.0 >= x0 && q.0 <= x1 && q.1 >= y0 && q.1 <= y1;
    if d.0 * d.0 >= 1.0e-7 {
        try_t((x0 - a.0) / d.0, &iy);
        try_t((x1 - a.0) / d.0, &iy);
    }
    if d.1 * d.1 >= 1.0e-7 {
        try_t((y0 - a.1) / d.1, &ix);
        try_t((y1 - a.1) / d.1, &ix);
    }
    if d.2 * d.2 >= 1.0e-7 {
        try_t((z0 - a.2) / d.2, &iz);
        try_t((z1 - a.2) / d.2, &iz);
    }
    best.map(|b| b.1)
}

/// adm.a 반복 그대로 (200 걸음)
fn ray_blocks(srv: &Server, from: (f64, f64, f64), to: (f64, f64, f64)) -> Option<((i32, i32, i32), (f64, f64, f64))> {
    ray_blocks_as(srv, from, to, true)
}

/// ray_blocks_as + 맞은 면 (auh.b sideHit: 0 아래 1 위 2 북 3 남 4 서 5 동). 면은 맞은 점이 놓인 상자 면으로 고른다
/// (aug.a calculateIntercept 는 가장 가까운 면 교점 — 모서리 동점은 x→y→z 가 아닌 아래 순서라 미확인)
pub(crate) fn ray_blocks_face(srv: &Server, from: (f64, f64, f64), to: (f64, f64, f64), need_box: bool) -> Option<((i32, i32, i32), (f64, f64, f64), u8)> {
    let (p, q) = ray_blocks_as(srv, from, to, need_box)?;
    let s = srv.world.get(p.0, p.1, p.2);
    let bb = bounds().get(&s).copied().unwrap_or([0.0, 0.0, 0.0, 1.0, 1.0, 1.0]);
    let e = 1.0e-7;
    let (x0, y0, z0) = (p.0 as f64 + bb[0], p.1 as f64 + bb[1], p.2 as f64 + bb[2]);
    let (x1, y1, z1) = (p.0 as f64 + bb[3], p.1 as f64 + bb[4], p.2 as f64 + bb[5]);
    let face = if (q.0 - x0).abs() < e {
        4
    } else if (q.0 - x1).abs() < e {
        5
    } else if (q.1 - y0).abs() < e {
        0
    } else if (q.1 - y1).abs() < e {
        1
    } else if (q.2 - z0).abs() < e {
        2
    } else {
        3
    };
    Some((p, q, face))
}

/// need_box = ignoreBlockWithoutBoundingBox (화살 true, 던진 것 wy 는 false — 풀·꽃도 맞힌다)
pub(crate) fn ray_blocks_as(srv: &Server, from: (f64, f64, f64), to: (f64, f64, f64), need_box: bool) -> Option<((i32, i32, i32), (f64, f64, f64))> {
    let mut a = from;
    let (ex, ey, ez) = (to.0.floor() as i32, to.1.floor() as i32, to.2.floor() as i32);
    let (mut x, mut y, mut z) = (a.0.floor() as i32, a.1.floor() as i32, a.2.floor() as i32);
    let test = |p: (i32, i32, i32), a: (f64, f64, f64)| {
        let s = srv.world.get(p.0, p.1, p.2);
        if (!need_box || has_collision(s)) && can_collide(s) {
            clip(p, s, a, to).map(|q| (p, q))
        } else {
            None
        }
    };
    if let Some(h) = test((x, y, z), a) {
        return Some(h);
    }
    for _ in 0..=200 {
        if a.0.is_nan() || a.1.is_nan() || a.2.is_nan() {
            return None;
        }
        if x == ex && y == ey && z == ez {
            return None;
        }
        let (mut fx, mut fy, mut fz) = (true, true, true);
        let (mut nx, mut ny, mut nz) = (999.0, 999.0, 999.0);
        if ex > x {
            nx = x as f64 + 1.0;
        } else if ex < x {
            nx = x as f64;
        } else {
            fx = false;
        }
        if ey > y {
            ny = y as f64 + 1.0;
        } else if ey < y {
            ny = y as f64;
        } else {
            fy = false;
        }
        if ez > z {
            nz = z as f64 + 1.0;
        } else if ez < z {
            nz = z as f64;
        } else {
            fz = false;
        }
        let (mut tx, mut ty, mut tz) = (999.0, 999.0, 999.0);
        let d = (to.0 - a.0, to.1 - a.1, to.2 - a.2);
        if fx {
            tx = (nx - a.0) / d.0;
        }
        if fy {
            ty = (ny - a.1) / d.1;
        }
        if fz {
            tz = (nz - a.2) / d.2;
        }
        if tx == -0.0 {
            tx = -1.0e-4;
        }
        if ty == -0.0 {
            ty = -1.0e-4;
        }
        if tz == -0.0 {
            tz = -1.0e-4;
        }
        let face;
        if tx < ty && tx < tz {
            face = if ex > x { 4 } else { 5 };
            a = (nx, a.1 + d.1 * tx, a.2 + d.2 * tx);
        } else if ty < tz {
            face = if ey > y { 0 } else { 1 };
            a = (a.0 + d.0 * ty, ny, a.2 + d.2 * ty);
        } else {
            face = if ez > z { 2 } else { 3 };
            a = (a.0 + d.0 * tz, a.1 + d.1 * tz, nz);
        }
        x = a.0.floor() as i32 - (face == 5) as i32;
        y = a.1.floor() as i32 - (face == 1) as i32;
        z = a.2.floor() as i32 - (face == 3) as i32;
        if let Some(h) = test((x, y, z), a) {
            return Some(h);
        }
    }
    None
}

// ───────── 틱 ─────────

pub fn tick(srv: &mut Server) {
    tick_stuck(srv);
    snowball::tick(srv);
    let mut list = ARROWS.with(|v| std::mem::take(&mut *v.borrow_mut()));
    for a in list.iter_mut() {
        step(srv, a);
    }
    list.retain(|a| !a.removed);
    ARROWS.with(|v| {
        let mut v = v.borrow_mut();
        // step 중 새로 쏜 화살 (없겠지만) 뒤에
        let mut newer = std::mem::take(&mut *v);
        list.append(&mut newer);
        *v = list;
    });
}

fn destroy(srv: &Server, eid: i32) {
    let mut o = Out::id(0x13);
    o.varint(1).varint(eid);
    srv.broadcast(o);
}

fn teleport(srv: &Server, a: &Arrow) {
    let ang = |f: f32| (f * 256.0 / 360.0) as i32 as i8;
    let mut o = Out::id(0x18);
    o.varint(a.eid).i32((a.x * 32.0).floor() as i32).i32((a.y * 32.0).floor() as i32).i32((a.z * 32.0).floor() as i32).i8(ang(a.yaw)).i8(ang(a.pitch)).bool(false);
    srv.broadcast(o);
}

/// 상자 안 블록 훑기 (adm.a(aug, arm, pk) handleMaterialAcceleration / isMaterialInBB 의 칸 범위: floor(min) .. floor(max + 1))
fn any_block_in(srv: &Server, min: (f64, f64, f64), max: (f64, f64, f64), f: impl Fn(u16) -> bool) -> bool {
    for x in min.0.floor() as i32..(max.0 + 1.0).floor() as i32 {
        for y in min.1.floor() as i32..(max.1 + 1.0).floor() as i32 {
            for z in min.2.floor() as i32..(max.2 + 1.0).floor() as i32 {
                if (0..256).contains(&y) && f(srv.world.get(x, y, z) >> 4) {
                    return true;
                }
            }
        }
    }
    false
}

/// 화살 몸 상자 (pk.b(x,y,z) setPosition: 가로 w/2, 발부터 h)
fn arrow_bb(a: &Arrow) -> ((f64, f64, f64), (f64, f64, f64)) {
    let hw = (a.w / 2.0) as f64;
    ((a.x - hw, a.y, a.z - hw), (a.x + hw, a.y + a.h as f64, a.z + hw))
}

/// pk.K onEntityUpdate 가운데 화살에 닿는 것: 물 (W: 상자 y 0.4 줄이고 0.001 줄여 물 칸 → 불 끔), 불 줄기, 용암 (상자 0.1/0.4 줄여 → 불 15 초).
/// 돌려주는 값 = pk.Y inWater (이번 틱 끌림 0.6 에 씀)
fn entity_update(srv: &Server, a: &mut Arrow) -> bool {
    let (lo, hi) = arrow_bb(a);
    let water = any_block_in(srv, (lo.0 + 0.001, lo.1 + 0.4 + 0.001, lo.2 + 0.001), (hi.0 - 0.001, hi.1 - 0.4 - 0.001, hi.2 - 0.001), |id| matches!(id, 8 | 9));
    if water {
        a.fire = 0;
    }
    if a.fire > 0 {
        a.fire -= 1;
    }
    let lava = any_block_in(srv, (lo.0 + 0.1, lo.1 + 0.4, lo.2 + 0.1), (hi.0 - 0.1, hi.1 - 0.4, hi.2 - 0.1), |id| matches!(id, 10 | 11));
    if lava && a.fire < 15 * 20 {
        a.fire = 15 * 20;
    }
    water
}

/// pk.U isWet: 물 안 또는 발·머리 칸에 비 (adm.C: 비 오는 중 + 하늘이 보임 + 높이표 이하가 아님. 바이옴 강수 여부는 안 봄)
fn wet(srv: &Server, a: &Arrow, in_water: bool) -> bool {
    if in_water {
        return true;
    }
    if !crate::weather::is_raining(srv) {
        return false;
    }
    let rain_at = |y: f64| {
        let (x, y, z) = (a.x.floor() as i32, y.floor() as i32, a.z.floor() as i32);
        match srv.world.chunks.get(&(x >> 4, z >> 4)) {
            Some(c) => y >= c.height[(((z & 15) << 4) | (x & 15)) as usize],
            None => false,
        }
    };
    rain_at(a.y) || rain_at(a.y + a.h as f64)
}

/// 화살이 맞힐 수 있는 것
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    Player(usize),
    Mob(i32),
    /// 드래곤 조각·엔더 수정 (end.rs)
    End(i32),
    /// 갑옷 거치대 (armorstand.rs)
    Stand(i32),
}

/// wq.t_ 의 엔티티 고르기: 화살 상자 + 이동 + 1 과 겹치는 (adm.b getEntitiesWithinAABBExcludingEntity, 관전 제외) ad() 인 것 가운데
/// 0.3 넓힌 상자와 선분 from→to 의 교점이 가장 가까운 것 (정품 비교 `d < 최소 || 최소 == 0`)
fn pick_entity(srv: &Server, a: &Arrow, from: (f64, f64, f64), to: (f64, f64, f64)) -> Option<Target> {
    let (lo, hi) = arrow_bb(a);
    let ex = |lo: f64, hi: f64, v: f64| if v < 0.0 { (lo + v - 1.0, hi + 1.0) } else { (lo - 1.0, hi + v + 1.0) };
    let (bx0, bx1) = ex(lo.0, hi.0, a.vx);
    let (by0, by1) = ex(lo.1, hi.1, a.vy);
    let (bz0, bz1) = ex(lo.2, hi.2, a.vz);
    // aug.b(aug) intersectsWith (엄격 부등호)
    let touches = |b: [f64; 6]| b[3] > bx0 && b[0] < bx1 && b[4] > by0 && b[1] < by1 && b[5] > bz0 && b[2] < bz1;
    let mut best: Option<(Target, f64)> = None;
    let mut consider = |t: Target, eid: i32, b: [f64; 6]| {
        if !touches(b) {
            return;
        }
        if Some(eid) == a.shooter && a.air_ticks < 5 {
            return;
        }
        if let Some(q) = aabb_clip((b[0] - 0.3, b[1] - 0.3, b[2] - 0.3, b[3] + 0.3, b[4] + 0.3, b[5] + 0.3), from, to) {
            let d = ((q.0 - from.0).powi(2) + (q.1 - from.1).powi(2) + (q.2 - from.2).powi(2)).sqrt();
            if best.is_none_or(|(_, bd)| d < bd || bd == 0.0) {
                best = Some((t, d));
            }
        }
    };
    // 정품 목록 순서는 청크별 엔티티 순서 — 여기선 플레이어 다음 몹 (같은 거리일 때만 차이)
    for (k, p) in srv.players.iter().enumerate() {
        if !p.joined || p.dead || p.spectator() {
            continue;
        }
        consider(Target::Player(k), p.eid, p.bb6());
    }
    for m in srv.mobs.list.iter() {
        // pr.ad(): 죽는 중(체력 0, 20틱)도 아직 isDead 가 아니라 후보 — 맞히면 피해가 거부돼 튕긴다
        if m.removed {
            continue;
        }
        let bb = m.b.bb;
        consider(Target::Mob(m.eid), m.eid, [bb.min.x, bb.min.y, bb.min.z, bb.max.x, bb.max.y, bb.max.z]);
    }
    for (eid, bb) in crate::armorstand::hittable(srv) {
        consider(Target::Stand(eid), eid, [bb.min.x, bb.min.y, bb.min.z, bb.max.x, bb.max.y, bb.max.z]);
    }
    for (eid, bb) in crate::end::boxes(srv).into_iter().chain(crate::fireball::boxes(srv)) {
        consider(Target::End(eid), eid, [bb.min.x, bb.min.y, bb.min.z, bb.max.x, bb.max.y, bb.max.z]);
    }
    best.map(|b| b.0)
}

/// wq.t_() onUpdate
fn step(srv: &mut Server, a: &mut Arrow) {
    if a.y < -64.0 {
        a.removed = true;
        destroy(srv, a.eid);
        return;
    }
    // pk.t_ → pk.K
    let in_water = entity_update(srv, a);
    if a.in_ground {
        let s = srv.world.get(a.tile.0, a.tile.1, a.tile.2);
        if a.shake > 0 {
            a.shake -= 1;
        }
        if s == a.in_state {
            a.life += 1;
            if a.life >= 1200 {
                a.removed = true;
                destroy(srv, a.eid);
                return;
            }
        } else {
            // 박힌 블록이 사라짐 → 다시 떨어짐
            a.in_ground = false;
            rng(|r| {
                a.vx *= (r.next_float() * 0.2) as f64;
                a.vy *= (r.next_float() * 0.2) as f64;
                a.vz *= (r.next_float() * 0.2) as f64;
            });
            a.life = 0;
            a.air_ticks = 0;
        }
        if a.in_ground {
            send_burning(srv, a);
            pickup(srv, a);
            return;
        }
    } else if a.shake > 0 {
        a.shake -= 1;
    }
    a.air_ticks += 1;
    let from = (a.x, a.y, a.z);
    let mut to = (a.x + a.vx, a.y + a.vy, a.z + a.vz);
    let block = ray_blocks(srv, from, to);
    if let Some((_, q)) = block {
        to = q;
    }
    let mut ent = pick_entity(srv, a, from, to);
    let mut block = block;
    // wn 대상: 크리에이티브 (bA.a disableDamage) 면 맞힘 전체를 버린다 (블록 박힘도 이번 틱엔 없음). 정품 팀 검사(canAttackPlayer) 없음
    if let Some(Target::Player(k)) = ent {
        if srv.players[k].creative() {
            ent = None;
            block = None;
        }
    }
    // ---- mods v6 서버 ---- PROJECTILE_HIT PRE: 막으면 바로 위 크리에이티브 대상처럼 맞힘 전체를 버린다 (화살은 그대로 날아감)
    if (ent.is_some() || block.is_some()) && crate::v5::event::wants(srv, crate::v5::event::kind::PROJECTILE_HIT, crate::v5::event::PRE | crate::v5::event::POST) {
        let teid = match ent {
            Some(Target::Player(k)) => srv.players[k].eid,
            Some(Target::Mob(e) | Target::End(e) | Target::Stand(e)) => e,
            None => -1,
        };
        let (bp, hk) = match (ent, block) {
            (Some(_), _) => ((0, 0, 0), 1.0),
            (None, Some((p, _))) => (p, 2.0),
            _ => ((0, 0, 0), 0.0),
        };
        let nums = vec![a.eid as f64, a.shooter.unwrap_or(-1) as f64, teid as f64, bp.0 as f64, bp.1 as f64, bp.2 as f64, hk];
        if crate::v5::event::wants(srv, crate::v5::event::kind::PROJECTILE_HIT, crate::v5::event::PRE) && crate::v5::event::pre(srv, crate::v5::event::Event::pre(crate::v5::event::kind::PROJECTILE_HIT, nums.clone())).0 {
            ent = None;
            block = None;
        } else if crate::v5::event::wants(srv, crate::v5::event::kind::PROJECTILE_HIT, crate::v5::event::POST) {
            crate::v5::event::fire(srv, crate::v5::event::Event::post(crate::v5::event::kind::PROJECTILE_HIT, nums));
        }
    }
    if let Some(t) = ent {
        hit_entity(srv, a, t);
    } else if let Some((p, q)) = block {
        // 박힘: 맞은 자리에서 0.05 뒤로
        a.tile = p;
        a.in_state = srv.world.get(p.0, p.1, p.2);
        a.vx = (q.0 - a.x) as f32 as f64;
        a.vy = (q.1 - a.y) as f32 as f64;
        a.vz = (q.2 - a.z) as f32 as f64;
        let l = (a.vx * a.vx + a.vy * a.vy + a.vz * a.vz).sqrt() as f32 as f64;
        a.x -= a.vx / l * 0.05f32 as f64;
        a.y -= a.vy / l * 0.05f32 as f64;
        a.z -= a.vz / l * 0.05f32 as f64;
        let pitch = 1.2 / (rng(|r| r.next_float()) * 0.2 + 0.9);
        sound(srv, "random.bowhit", a.x, a.y, a.z, 1.0, pitch);
        a.in_ground = true;
        a.shake = 7;
        a.crit = false;
        let mut m = Out::id(0x1C);
        m.varint(a.eid).u8(16).i8(0).u8(0x7F);
        srv.broadcast(m);
    }
    a.x += a.vx;
    a.y += a.vy;
    a.z += a.vz;
    let h = (a.vx * a.vx + a.vz * a.vz).sqrt();
    a.yaw = (a.vx.atan2(a.vz) * 180.0 / std::f64::consts::PI) as f32;
    a.pitch = (a.vy.atan2(h) * 180.0 / std::f64::consts::PI) as f32;
    while a.pitch - a.prev_pitch < -180.0 {
        a.prev_pitch -= 360.0;
    }
    while a.pitch - a.prev_pitch >= 180.0 {
        a.prev_pitch += 360.0;
    }
    while a.yaw - a.prev_yaw < -180.0 {
        a.prev_yaw -= 360.0;
    }
    while a.yaw - a.prev_yaw >= 180.0 {
        a.prev_yaw += 360.0;
    }
    a.pitch = a.prev_pitch + (a.pitch - a.prev_pitch) * 0.2;
    a.yaw = a.prev_yaw + (a.yaw - a.prev_yaw) * 0.2;
    a.prev_pitch = a.pitch;
    a.prev_yaw = a.yaw;
    let mut drag = 0.99f32 as f64;
    if in_water {
        drag = 0.6f32 as f64;
    }
    if wet(srv, a, in_water) {
        a.fire = 0;
    }
    // 정품은 박히는 틱에도 끌림·중력을 곱한다 (박힌 뒤엔 위 in_ground 갈래로 빠져 안 움직임)
    a.vx *= drag;
    a.vy *= drag;
    a.vz *= drag;
    a.vy -= 0.05f32 as f64;
    send_burning(srv, a);
    // EntityTrackerEntry (화살: 갱신 20틱, 속도 안 보냄) — 박힐 때와 20틱마다 자리
    if a.in_ground || srv.tick % 20 == 0 {
        teleport(srv, a);
    }
}

/// pk.K 끝 b(0, 불) — 바뀌면 S1C 0
fn send_burning(srv: &Server, a: &mut Arrow) {
    let burning = a.fire > 0;
    if burning != a.burn_sent {
        a.burn_sent = burning;
        let mut m = Out::id(0x1C);
        m.varint(a.eid).u8(0).i8(burning as i8).u8(0x7F);
        srv.broadcast(m);
    }
}

/// 쏜 쪽 (ow.j getEntity): 위치·이름 JSON. 쏜 쪽이 없거나 사라졌으면 화살 자신 (정품 ow.a(this, this))
fn shooter_of(srv: &Server, a: &Arrow) -> ((f64, f64, f64), String, Option<usize>) {
    if let Some(e) = a.shooter {
        if let Some(k) = srv.players.iter().position(|p| p.eid == e) {
            let p = &srv.players[k];
            return ((p.x, p.y, p.z), format!("{:?}", p.name), Some(k));
        }
        if let Some(m) = srv.mobs.list.iter().find(|m| m.eid == e) {
            return ((m.b.pos.x, m.b.pos.y, m.b.pos.z), format!("{{\"translate\":\"{}\"}}", m.kind.lang()), None);
        }
        if let Some(k) = a.shooter_kind {
            return ((a.x, a.y, a.z), format!("{{\"translate\":\"{}\"}}", k.lang()), None);
        }
    }
    ((a.x, a.y, a.z), "{\"translate\":\"entity.Arrow.name\"}".into(), None)
}

/// 화염 보호 (acr.a(pk, int)): 갑옷 가운데 가장 높은 단계 × 0.15 만큼 덜
fn fire_ticks_for(armor: &[Option<Item>], secs: i32) -> i32 {
    let mut i = secs * 20;
    let lvl = armor.iter().map(|e| enchant::level(e.as_ref(), crate::enchant::FIRE_PROTECTION)).max().unwrap_or(0);
    if lvl > 0 {
        i -= (i as f32 * (lvl as f32 * 0.15)).floor() as i32;
    }
    i
}

/// wq.t_ 의 엔티티 맞힘: 피해 = ceil(속도 × damage) (+ 치명 rand(피해/2+2)), 불붙은 화살이면 대상 불 5 초 (엔더맨 빼고),
/// 맞으면 꽂힌 화살 +1·밀치기·S2B 6·random.bowhit 다음 사라짐 (엔더맨은 순간이동하고 화살은 계속), 거부되면 ×−0.1 튕김
fn hit_entity(srv: &mut Server, a: &mut Arrow, t: Target) {
    let speed = (a.vx * a.vx + a.vy * a.vy + a.vz * a.vz).sqrt() as f32;
    // ns.f(double) ceiling
    let mut dmg = (speed as f64 * a.damage).ceil() as i32;
    if a.crit {
        dmg += rng(|r| r.next_int_n(dmg / 2 + 2));
    }
    let (from, sname, shooter_k) = shooter_of(srv, a);
    let enderman = matches!(t, Target::Mob(e) if srv.mobs.list.iter().any(|m| m.eid == e && m.kind == crate::mob::Kind::Enderman));
    if a.fire > 0 && !enderman {
        match t {
            Target::Player(k) => {
                let ticks = fire_ticks_for(&srv.players[k].inv.armor, 5);
                let p = &mut srv.players[k];
                if p.fire < ticks {
                    p.fire = ticks;
                }
            }
            Target::Mob(e) => {
                if let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == e) {
                    crate::mob::living::set_fire(m, 5);
                    m.meta_dirty = true;
                }
            }
            Target::End(_) => {}
            // pk.e(5): um 은 setFire 를 그대로 받는다
            Target::Stand(e) => {
                if let Some(s) = srv.dims.here.stands.iter_mut().find(|s| s.eid == e) {
                    s.fire = s.fire.max(100);
                }
            }
        }
    }
    let ok = match t {
        Target::Player(k) => {
            let ok = hurt_player(srv, a, k, dmg, from, &sname);
            // ---- isrv12 ---- afa.a(vp) arrowHit: 사용자 효과를 그대로
            if ok {
                for e in a.effects.clone() {
                    crate::potion::add(srv, k, e);
                }
            }
            ok
        }
        // ue → ug.a(ue, ow, float): 쏜 쪽이 플레이어면 피해, 늘 true. 수정은 무엇이든 폭발
        // ws.a(ow, float): 화살 (ow.j = 쏜 쪽, 없으면 화살) 시선으로 큰 화염구를 되받아침
        Target::End(e) if crate::fireball::is_fireball(srv, e) => {
            let look = match (shooter_k, a.shooter.and_then(|s| srv.mobs.list.iter().find(|m| m.eid == s))) {
                (Some(k), _) => crate::fireball::player_look(srv, k),
                (None, Some(m)) => crate::fireball::look_of(m.pitch, m.head_yaw),
                _ => crate::fireball::look_of(a.pitch, a.yaw),
            };
            let by = a.shooter.unwrap_or(-1);
            crate::fireball::deflect(srv, e, by, a.shooter_player, look)
        }
        // um.a(ow 화살): 늘 false (튕김) — 그 앞에서 화살을 없애면(J) 여기서 바로 사라진다
        Target::Stand(e) => {
            if crate::armorstand::damage(srv, e, crate::armorstand::Src::Arrow(shooter_k)) {
                a.removed = true;
                destroy(srv, a.eid);
                return;
            }
            false
        }
        Target::End(e) => {
            let src = if a.shooter_player { crate::end::Src::Player { x: from.0, z: from.2 } } else { crate::end::Src::Other };
            crate::end::hurt(srv, e, dmg as f32, src).unwrap_or(false)
        }
        Target::Mob(e) => {
            let src = crate::mob::living::Source::Arrow { shooter: a.shooter, player: a.shooter_player, kind: a.shooter_kind };
            let ok = crate::mob::living::hurt_mob(srv, e, dmg as f32, src, Some(crate::mob::phys::DVec3::new(from.0, from.1, from.2)), None);
            // ---- isrv12b ---- vp.a(ur, float) 성공 + 공격자가 플레이어 → m.B player_hurt_entity (직접 엔티티 arrow)
            if ok && a.shooter_player && crate::v1122::blocks::on() {
                if let (Some(pi), Some(m)) = (a.shooter.and_then(|s| srv.players.iter().position(|p| p.eid == s)), srv.mobs.list.iter().find(|m| m.eid == e)) {
                    let ent = crate::v1122::advance::Ent::mob(m);
                    let d = crate::v1122::advance::Dmg { projectile: true, direct: Some("arrow"), ..Default::default() };
                    crate::v1122::advance::hurt_entity(srv, pi, ent, d, dmg as f32);
                }
            }
            if ok && !enderman {
                if let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == e) {
                    // ---- isrv12 ---- afa.a(vp)
                    for ef in a.effects.clone() {
                        crate::mob::effects::add(m, ef);
                    }
                    m.arrows += 1;
                    m.meta_dirty = true;
                    if a.punch > 0 {
                        let h = (a.vx * a.vx + a.vz * a.vz).sqrt() as f32 as f64;
                        if h > 0.0 {
                            // pk.g addVelocity
                            m.b.vel.x += a.vx * a.punch as f64 * 0.6f32 as f64 / h;
                            m.b.vel.y += 0.1;
                            m.b.vel.z += a.vz * a.punch as f64 * 0.6f32 as f64 / h;
                            m.b.air_borne = true;
                            m.track.velocity_changed = true;
                        }
                    }
                }
            }
            ok
        }
    };
    if !ok {
        a.vx *= -0.1f32 as f64;
        a.vy *= -0.1f32 as f64;
        a.vz *= -0.1f32 as f64;
        a.yaw += 180.0;
        a.prev_yaw += 180.0;
        a.air_ticks = 0;
        return;
    }
    // S2B 6: 다른 플레이어를 맞혔다는 소리 (쏜 플레이어에게)
    if let (Some(s), Target::Player(k)) = (shooter_k, t) {
        if s != k {
            let mut o = Out::id(0x2B);
            o.u8(6).f32(0.0);
            srv.players[s].conn.send(o);
        }
    }
    let pitch = 1.2 / (rng(|r| r.next_float()) * 0.2 + 0.9);
    sound(srv, "random.bowhit", a.x, a.y, a.z, 1.0, pitch);
    if !enderman {
        a.removed = true;
        destroy(srv, a.eid);
    }
}

/// wn.a(ow, float) → pr.a(ow, float) 를 플레이어에게: 무적 시간(hurt_time > 10)이면 지난 피해보다 커야 받고 그 차만큼,
/// 새로 맞으면 쏜 쪽에서 넉백 (pr.a(pk, float, double, double), 서버가 플레이어 속도를 몰라 motion/2 = 0) + 밀치기 → S12.
/// 화살 출처는 난이도 배율 없음 (ox.r: 직접 엔티티 = 화살은 pr 이 아님)
fn hurt_player(srv: &mut Server, a: &Arrow, k: usize, dmg: i32, from: (f64, f64, f64), sname: &str) -> bool {
    // lf.a(ow, float): 쏜 쪽(wq.c)이 플레이어인데 pvp·팀이 막으면 피해 없음
    if crate::combat::pvp_blocks(srv, k, a.shooter) {
        return false;
    }
    let p = &srv.players[k];
    if p.dead || p.health <= 0.0 || p.mode == 1 || p.mode == 3 {
        return false;
    }
    let fresh = p.hurt_time <= 10;
    if !fresh && dmg as f32 <= p.last_damage {
        return false;
    }
    let tname = p.name.clone();
    // oy("arrow", 화살, 쏜 쪽).b(pr): 쏜 쪽(pr)의 손 아이템이 이름 붙은 활이면 death.attack.arrow.item (PVP-DIFF 15, pvp-pot)
    let held = a.shooter.and_then(|e| crate::death_msg::held_of(srv, e));
    let json = crate::death_msg::json("arrow", &format!("{:?}", tname), sname, held.as_ref());
    let (px, pz, peid) = (p.x, p.z, p.eid);
    crate::v5::event::set_attacker(a.shooter.unwrap_or(-1)); // ---- mods v6 서버 ----
    // ---- s1122 ---- ur.a(aeh, vg) causeArrowDamage: 발사체, 위치는 화살 (ut.v 직접 엔티티). 1.8.9 서버는 hurt_ex 가 무시
    crate::v1122::shield::set(crate::v1122::shield::Src { x: a.x, y: a.y, z: a.z, attacker: crate::v1122::shield::Attacker::None, projectile: true });
    // wq.t_ 224: if (d.a(ow, dmg)) — 거짓이면 화살은 튕긴다 (뒤 갈래)
    let Some(flag) = crate::tick::hurt_ex(srv, k, dmg as f32, &json, true) else { return false };
    let fresh = fresh && flag;
    crate::mob::more::note_player_hurt(peid, a.shooter, srv.tick);
    add_stuck(srv, peid);
    {
        // pr.a(pk, float, double, double): 새 타격(flag)에서만 — 맞기 전 서버 속도(player_phys)의 절반 + 0.4, 그 속도가 남는다.
        // Punch(wq.au) 는 a(...) 가 참이면 늘 g(…) addVelocity (wq.java:226-229) — 무적 틱 안 더 센 화살도. g 는 G 를 안 켜므로
        // S12 는 새 타격(ac() → G)일 때만 트래커가 보낸다
        let prev = srv.players[k].vel;
        let mut v = if fresh {
            let kb = crate::v1122::combat::player_hurt_knockback(srv, k, prev, from.0 - px, from.2 - pz, &mut || rng(|r| r.next_double()));
            (kb.x, kb.y, kb.z)
        } else {
            (prev.x, prev.y, prev.z)
        };
        if a.punch > 0 {
            let h = (a.vx * a.vx + a.vz * a.vz).sqrt() as f32 as f64;
            if h > 0.0 {
                v.0 += a.vx * a.punch as f64 * 0.6f32 as f64 / h;
                v.1 += 0.1;
                v.2 += a.vz * a.punch as f64 * 0.6f32 as f64 / h;
            }
        }
        srv.players[k].vel = crate::mob::phys::DVec3::new(v.0, v.1, v.2);
        if fresh {
            let c = |x: f64| (x.clamp(-3.9, 3.9) * 8000.0) as i16;
            let mut o = Out::id(0x12);
            o.varint(peid).i16(c(v.0)).i16(c(v.1)).i16(c(v.2));
            srv.players[k].conn.send(o);
        }
    }
    true
}

// ───────── 저장 (청크 Entities, 정품 pk.e/f + wq.b/a) ─────────

pub fn is_arrow_tag(t: &crate::nbt::Tag) -> bool {
    t.compound().is_some_and(|c| c.str("id") == "Arrow")
}

/// wq.b(dn) + pk.e(dn) writeToNBT
pub fn write_nbt(a: &Arrow) -> crate::nbt::Compound {
    use crate::nbt::Tag;
    let mut t = a.extra.clone();
    t.set("id", Tag::Str("Arrow".into()));
    t.set("Pos", Tag::doubles(&[a.x, a.y, a.z]));
    t.set("Motion", Tag::doubles(&[a.vx, a.vy, a.vz]));
    t.set("Rotation", Tag::floats(&[a.yaw, a.pitch]));
    t.set("FallDistance", Tag::Float(0.0));
    t.set("Fire", Tag::Short(a.fire as i16));
    t.set("Air", Tag::Short(300));
    t.set("OnGround", Tag::Byte(0));
    if !t.has("Dimension") {
        t.set("Dimension", Tag::Int(0));
    }
    if !t.has("Invulnerable") {
        t.set("Invulnerable", Tag::Byte(0));
    }
    if !t.has("PortalCooldown") {
        t.set("PortalCooldown", Tag::Int(0));
    }
    t.set("UUIDMost", Tag::Long((a.uuid >> 64) as u64 as i64));
    t.set("UUIDLeast", Tag::Long(a.uuid as u64 as i64));
    t.set("xTile", Tag::Short(a.tile.0 as i16));
    t.set("yTile", Tag::Short(a.tile.1 as i16));
    t.set("zTile", Tag::Short(a.tile.2 as i16));
    t.set("life", Tag::Short(a.life as i16));
    // afh.c.c(블록) 이름 — 공기는 "minecraft:air"
    let id = a.in_state >> 4;
    let r = crate::block::row(id);
    t.set("inTile", Tag::Str(if r.known { format!("minecraft:{}", r.name) } else { String::new() }));
    t.set("inData", Tag::Byte((a.in_state & 15) as i8));
    t.set("shake", Tag::Byte(a.shake as i8));
    t.set("inGround", Tag::Byte(a.in_ground as i8));
    t.set("pickup", Tag::Byte(a.pickup as i8));
    t.set("damage", Tag::Double(a.damage));
    t
}

/// wq.a(dn) + pk.f(dn) readFromNBT (쏜 쪽은 저장되지 않는다 → 없음, 몸 0.5×0.5)
pub fn read_nbt(t: &crate::nbt::Compound) -> Option<Arrow> {
    use crate::nbt::Tag;
    let f = |k: &str| t.list(k).iter().map(|v| v.float().unwrap_or(0.0)).collect::<Vec<f64>>();
    let pos = f("Pos");
    if pos.len() != 3 {
        return None;
    }
    let rot = f("Rotation");
    let (yaw, pitch) = if rot.len() == 2 { (rot[0] as f32, rot[1] as f32) } else { (0.0, 0.0) };
    let mut a = blank(pos[0], pos[1], pos[2], yaw, pitch);
    let mot = f("Motion");
    if mot.len() == 3 {
        let c = |v: f64| if v.abs() > 10.0 { 0.0 } else { v };
        a.vx = c(mot[0]);
        a.vy = c(mot[1]);
        a.vz = c(mot[2]);
    }
    a.fire = t.int("Fire") as i32;
    if t.has("UUIDMost") {
        a.uuid = ((t.int("UUIDMost") as u64 as u128) << 64) | t.int("UUIDLeast") as u64 as u128;
    }
    a.tile = (t.int("xTile") as i32, t.int("yTile") as i32, t.int("zTile") as i32);
    a.life = t.int("life") as i32;
    let block = match t.get("inTile") {
        Some(Tag::Str(n)) => crate::block::block_by_name(n).unwrap_or(0),
        Some(v) => (v.int().unwrap_or(0) & 255) as u16,
        None => 0,
    };
    a.in_state = (block << 4) | (t.int("inData") & 15) as u16;
    a.shake = (t.int("shake") & 255) as i32;
    a.in_ground = t.int("inGround") == 1;
    if let Some(d) = t.get("damage").and_then(Tag::float) {
        a.damage = d;
    }
    if let Some(p) = t.get("pickup").and_then(Tag::int) {
        a.pickup = p as i32;
    } else if let Some(p) = t.get("player").and_then(Tag::int) {
        a.pickup = (p != 0) as i32;
    }
    a.extra = t.clone();
    Some(a)
}

/// 청크에서 꺼낸 화살 넣기 (같은 UUID 가 이미 있으면 건너뜀)
pub fn load_tag(srv: &mut Server, t: &crate::nbt::Compound) {
    let Some(a) = read_nbt(t) else { return };
    if ARROWS.with(|v| v.borrow().iter().any(|o| o.uuid == a.uuid)) {
        return;
    }
    spawn(srv, a);
}

/// 저장 직전: 화살마다 (있는 청크, NBT)
pub fn saved() -> Vec<((i32, i32), crate::nbt::Compound)> {
    ARROWS.with(|v| v.borrow().iter().filter(|a| !a.removed).map(|a| (((a.x.floor() as i32) >> 4, (a.z.floor() as i32) >> 4), write_nbt(a))).collect())
}

/// 저장 뒤: 내려간 청크에 있던 화살은 목록에서 뺀다 (이미 저장됨)
pub fn forget_unloaded(srv: &Server) {
    let gone: Vec<i32> = ARROWS.with(|v| {
        let mut v = v.borrow_mut();
        let mut gone = Vec::new();
        v.retain(|a| {
            let keep = srv.world.chunks.contains_key(&((a.x.floor() as i32) >> 4, (a.z.floor() as i32) >> 4));
            if !keep {
                gone.push(a.eid);
            }
            keep
        });
        gone
    });
    for e in gone {
        destroy(srv, e);
    }
}

/// wq.d(wn) onCollideWithPlayer: 박혀 있고 흔들림 끝, 플레이어 상자와 겹치면
fn pickup(srv: &mut Server, a: &mut Arrow) {
    if a.shake > 0 {
        return;
    }
    for i in 0..srv.players.len() {
        let p = &srv.players[i];
        if p.dead || p.spectator() {
            continue;
        }
        // 플레이어 상자 (가로 1, 세로 0.5 넓힘 — wn.m onLivingUpdate 의 줍기 상자) 와 화살 상자
        let hit = a.x + 0.25 > p.x - 0.3 - 1.0 && a.x - 0.25 < p.x + 0.3 + 1.0 && a.y + 0.5 > p.y - 0.5 && a.y < p.y + 1.8 + 0.5 && a.z + 0.25 > p.z - 0.3 - 1.0 && a.z - 0.25 < p.z + 0.3 + 1.0;
        if !hit {
            continue;
        }
        let mut ok = a.pickup == 1 || (a.pickup == 2 && p.creative());
        if a.pickup == 1 {
            let room = srv.players[i].inv.add(Item::new(262, 1, 0));
            if room.is_some() {
                ok = false;
            }
        }
        if ok {
            let eid = srv.players[i].eid;
            let pitch = ((srv.randf() - srv.randf()) * 0.7 + 1.0) * 2.0;
            sound(srv, "random.pop", a.x, a.y, a.z, 0.2, pitch);
            let mut o = Out::id(0x0D);
            o.varint(a.eid).varint(eid);
            srv.broadcast(o);
            destroy(srv, a.eid);
            srv.send_inventory(i);
            a.removed = true;
            return;
        }
    }
}

pub mod snowball;
#[cfg(test)]
mod tests;

/// 차원 바꿔 끼우기 (dim.rs): 화살은 세계마다 따로
#[derive(Default)]
pub struct Stash(Vec<Arrow>);
pub fn swap_dim(s: &mut Stash) {
    ARROWS.with(|a| std::mem::swap(&mut *a.borrow_mut(), &mut s.0));
}
/// 차원 바꿔 끼우기: 지금 세계 화살 수 (시험)
pub fn count_here() -> usize {
    ARROWS.with(|a| a.borrow().len())
}

/// 차원 바꿔 끼우기: 플레이어에 꽂힌 화살 수도 차원마다 (tick_stuck 이 안 보이는 사람을 지움) — 옮길 때 꺼내 넣기
#[derive(Default)]
pub struct StuckStash(HashMap<i32, (i32, i32)>);
pub fn swap_stuck(s: &mut StuckStash) {
    STUCK.with(|m| std::mem::swap(&mut *m.borrow_mut(), &mut s.0));
}
pub fn take_stuck(eid: i32) -> Option<(i32, i32)> {
    STUCK.with(|m| m.borrow_mut().remove(&eid))
}
pub fn put_stuck(eid: i32, v: (i32, i32)) {
    STUCK.with(|m| m.borrow_mut().insert(eid, v));
}
