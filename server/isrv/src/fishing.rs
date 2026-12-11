//! 낚시 (정품 zq ItemFishingRod, ur EntityFishHook, us WeightedRandomFishable, oa WeightedRandom,
//! ack.g/h 바다의 행운·미끼, ns.a(Random,int,int)).
//!
//! - 낚싯대 346 우클릭: 이미 던진 훅이 있으면 l() 로 당긴다 (반환값 0..3 만큼 내구도).
//!   없으면 ur(adm, wn) 생성자 그대로 위치·속도·흔들림을 만들고 S0E 종류 90 (데이터 = 던진 사람 eid).
//! - 물속 입질: 상자 5조각의 물 비율, 비(雷) 면 n=2, 하늘 안 보이면 n--,
//!   aw(100..900 − 미끼×100) → ax(20..80) → splash → av(10..30) 동안 당기면 물고기.
//! - 결과표: world.rand < 쓰레기(0.1−행운×0.025−미끼×0.01) → 쓰레기,
//!   이어서 < 보물(0.05+행운×0.01−미끼×0.01) → 보물, 나머지 물고기 (85/10/5 기본).
//! - 당기면 엔티티는 플레이어 쪽으로 끌리고(3), 입질 중이면 아이템 엔티티(1)+경험치 1..6,
//!   땅에 박혔으면 2, 아니면 0.
//!
//! 정품과 다른 점: 입질 입자(S2A)와 world.spawnParticle 은 보내지 않고 소리만, 낚시 통계(na.C/D/E)는
//! 서버에 통계가 없어 생략. world.rand 는 우리 서버 xorshift (srv.randf) 라 정품 java Random 과 수열이 다르다.

use crate::enchant;
use crate::entity;
use crate::mob::phys::{Body, DVec3};
use crate::mob::rand::JRand;
use crate::proto::{Item, Out};
use crate::server::Server;
use std::cell::RefCell;

/// zq: 낚싯대
pub const ROD: i16 = 346;

pub struct Hook {
    pub eid: i32,
    /// 던진 사람 eid (ur.b angler)
    pub owner: i32,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub vx: f64,
    pub vy: f64,
    pub vz: f64,
    pub yaw: f32,
    pub pitch: f32,
    /// ur.A / ur.B (지난 틱 각)
    pub prev_yaw: f32,
    pub prev_pitch: f32,
    /// ur.c hookedEntity
    pub hooked: Option<i32>,
    /// ur.as inGround
    pub in_ground: bool,
    pub tile: (i32, i32, i32),
    pub in_state: u16,
    /// ur.a shake
    pub shake: i32,
    /// ur.aw (물고기 접근 기다림)
    pub wait: i32,
    /// ur.ax (입질까지 남은 틱)
    pub bite: i32,
    /// ur.av (입질 중 남은 틱 — >0 이면 당길 때 물고기)
    pub biting: i32,
    /// ur.ay (물고기 각)
    pub fish_angle: f32,
    /// ur.au (던진 뒤 틱 — 5틱 전엔 던진 사람을 안 맞힌다)
    pub ticks: i32,
    /// ur.at (땅에 박힌 틱, 1200 이면 사라짐)
    pub life: i32,
    pub removed: bool,
    /// 이번 틱 S0E 를 보냈는가 / 마지막 S18 자리
    pub spawned: bool,
    pub sent: (i32, i32, i32),
    pub rng: JRand,
}

thread_local! {
    static HOOKS: RefCell<Vec<Hook>> = const { RefCell::new(Vec::new()) };
    static NEXT: RefCell<i32> = const { RefCell::new(0x6000_0000) };
}

fn next_eid() -> i32 {
    NEXT.with(|n| {
        let mut n = n.borrow_mut();
        *n += 1;
        *n
    })
}

pub fn count() -> usize {
    HOOKS.with(|h| h.borrow().len())
}

/// 시험용: (eid, 던진 사람, x, y, z, biting)
pub fn list() -> Vec<(i32, i32, f64, f64, f64, i32)> {
    HOOKS.with(|h| h.borrow().iter().map(|h| (h.eid, h.owner, h.x, h.y, h.z, h.biting)).collect())
}

/// 시험용: 훅 하나의 상태를 직접 만든다 (물리 없이 입질·결과표 시험)
pub fn test_hook(owner: i32, x: f64, y: f64, z: f64) -> i32 {
    let mut h = blank(owner, x, y, z, 0.0, 0.0);
    h.rng = JRand::new(12345);
    let eid = h.eid;
    HOOKS.with(|v| v.borrow_mut().push(h));
    eid
}

// ───────── 결과표 (ur.d/e/f) ─────────

/// us WeightedRandomFishable: (id, damage, 무게, 손상 비율, 인챈트)
type Loot = (i16, i16, i32, f32, bool);

const JUNK: [Loot; 11] = [
    (301, 0, 10, 0.9, false), // leather_boots
    (334, 0, 10, 0.0, false), // leather
    (352, 0, 10, 0.0, false), // bone
    (373, 0, 10, 0.0, false), // potion (물병 — 손상값 0)
    (287, 0, 5, 0.0, false),  // string
    (346, 0, 2, 0.9, false),  // fishing_rod
    (281, 0, 10, 0.0, false), // bowl
    (280, 0, 5, 0.0, false),  // stick
    (351, 0, 1, 0.0, false),  // dye (검정 = 먹물, 개수 10)
    (131, 0, 10, 0.0, false), // tripwire_hook
    (367, 0, 10, 0.0, false), // rotten_flesh
];

const TREASURE: [Loot; 6] = [
    (111, 0, 1, 0.0, false),  // waterlily
    (421, 0, 1, 0.0, false),  // name_tag
    (329, 0, 1, 0.0, false),  // saddle
    (261, 0, 1, 0.25, true),  // bow
    (346, 0, 1, 0.25, true),  // fishing_rod
    (340, 0, 1, 0.0, true),   // book → 마법 부여된 책
];

const FISH: [Loot; 4] = [
    (349, 0, 60, 0.0, false), // cod
    (349, 1, 25, 0.0, false), // salmon
    (349, 2, 2, 0.0, false),  // clownfish
    (349, 3, 13, 0.0, false), // pufferfish
];

/// ur.m(): 쓰레기 확률 = 0.1 − 행운×0.025 − 미끼×0.01, 보물 = 0.05 + 행운×0.01 − 미끼×0.01 (0..1 로 자름)
fn chances(luck: i32, lure: i32) -> (f32, f32) {
    let junk = (0.1 - luck as f32 * 0.025 - lure as f32 * 0.01).clamp(0.0, 1.0);
    let treasure = (0.05 + luck as f32 * 0.01 - lure as f32 * 0.01).clamp(0.0, 1.0);
    (junk, treasure)
}

/// oa.a(Random, Collection) + us.a(Random)
fn pick(rng: &mut JRand, table: &[Loot]) -> Item {
    let total: i32 = table.iter().map(|t| t.2).sum();
    let mut k = rng.next_int_n(total);
    let mut e = &table[0];
    for t in table {
        k -= t.2;
        if k < 0 {
            e = t;
            break;
        }
    }
    let (id, damage, _, pct, ench) = *e;
    let mut it = Item::new(id, 1, damage);
    if id == 351 {
        it.count = 10; // new zx(zy.aW, 10, ...)
    }
    if pct > 0.0 {
        let max = crate::block::item(id as i32).map(|r| r.max_damage).unwrap_or(0);
        let j = (pct * max as f32) as i32;
        let inner = rng.next_int_n(j) + 1;
        let k = max - rng.next_int_n(inner);
        it.damage = k.min(j).max(1) as i16;
    }
    if ench {
        // ack.a(rand, stack, 30)
        it = add_random_enchantment(rng, it, 30);
    }
    it
}

/// ack.a(Random, zx, int) addRandomEnchantment (책이면 403 + StoredEnchantments)
fn add_random_enchantment(rng: &mut JRand, mut it: Item, level: i32) -> Item {
    let book = it.id == 340;
    let list = enchant::build_list(rng, &it, level);
    if book {
        it.id = 403;
    }
    if let Some(list) = list {
        for (id, lvl) in list {
            if book {
                enchant::add_stored(&mut it, id, lvl);
            } else {
                enchant::add(&mut it, id, lvl);
            }
        }
    }
    it
}

// ───────── 던지기 / 당기기 (zq.a, ur.l) ─────────

fn rod(srv: &Server, i: usize) -> Option<Item> {
    srv.players[i].inv.held_item().cloned().filter(|h| h.id == ROD)
}

fn owner_hook(srv: &Server, i: usize) -> Option<usize> {
    let eid = srv.players[i].eid;
    HOOKS.with(|h| h.borrow().iter().position(|h| h.owner == eid && !h.removed))
}

/// zq.a(zx, adm, wn): 던지거나 당긴다
pub fn use_rod(srv: &mut Server, i: usize) {
    if rod(srv, i).is_none() {
        return;
    }
    if owner_hook(srv, i).is_some() {
        let n = retrieve(srv, i);
        damage_rod(srv, i, n);
        return;
    }
    throw(srv, i);
    let pitch = 0.4 / (srv.randf() * 0.4 + 0.8);
    crate::mob::sound(srv, "random.bow", srv.players[i].x, srv.players[i].y, srv.players[i].z, 0.5, pitch);
}

fn throw(srv: &mut Server, i: usize) {
    let p = &srv.players[i];
    let (x, y, z) = (p.x, p.y + 1.62, p.z);
    let (yaw, pitch) = (p.yaw as f64, p.pitch as f64);
    let rad = |d: f64| d / 180.0 * std::f64::consts::PI;
    // ur(adm, wn)
    let hx = x - rad(yaw).cos() * 0.16;
    let hy = y - 0.1;
    let hz = z - rad(yaw).sin() * 0.16;
    let mut h = blank(p.eid, hx, hy, hz, p.yaw, p.pitch);
    let f = 0.4;
    h.vx = -rad(yaw).sin() * rad(pitch).cos() * f;
    h.vz = rad(yaw).cos() * rad(pitch).cos() * f;
    h.vy = -rad(pitch).sin() * f;
    // ur.c(v,w,x, 1.5F, 1.0F)
    let mut rng = JRand::new(srv.mobs.rng().next_long());
    shoot(&mut h, &mut rng, 1.5, 1.0);
    h.rng = rng;
    spawn_packet(srv, &h);
    HOOKS.with(|v| v.borrow_mut().push(h));
}

fn blank(owner: i32, x: f64, y: f64, z: f64, yaw: f32, pitch: f32) -> Hook {
    Hook {
        eid: next_eid(),
        owner,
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
        hooked: None,
        in_ground: false,
        tile: (0, 0, 0),
        in_state: 0,
        shake: 0,
        wait: 0,
        bite: 0,
        biting: 0,
        fish_angle: 0.0,
        ticks: 0,
        life: 0,
        removed: false,
        spawned: false,
        sent: (i32::MIN, i32::MIN, i32::MIN),
        rng: JRand::new(0),
    }
}

/// ur.c(double,double,double,float,float) shoot
fn shoot(h: &mut Hook, rng: &mut JRand, velocity: f32, inaccuracy: f32) {
    let mut f = (h.vx * h.vx + h.vy * h.vy + h.vz * h.vz).sqrt();
    if f < 1.0e-4 {
        f = 1.0;
    }
    h.vx /= f;
    h.vy /= f;
    h.vz /= f;
    h.vx += rng.next_gaussian() * 0.0075 * inaccuracy as f64;
    h.vy += rng.next_gaussian() * 0.0075 * inaccuracy as f64;
    h.vz += rng.next_gaussian() * 0.0075 * inaccuracy as f64;
    h.vx *= velocity as f64;
    h.vy *= velocity as f64;
    h.vz *= velocity as f64;
    let f1 = (h.vx * h.vx + h.vz * h.vz).sqrt();
    h.yaw = (h.vx.atan2(h.vz) * 180.0 / std::f64::consts::PI) as f32;
    h.pitch = (h.vy.atan2(f1) * 180.0 / std::f64::consts::PI) as f32;
    h.prev_yaw = h.yaw;
    h.prev_pitch = h.pitch;
    h.life = 0;
}

/// ur.t_ 의 `엔티티.a(ow.a(this, this.b), 0.0F)` — 낚싯찌가 엔티티에 닿았을 때의 0 피해 공격.
/// 맞았으면 true (그때만 걸린다). 출처는 ow.a(pk, pk) = oy "thrown" (찌가 직접, 던진 사람이 간접) 이라
/// 엔더맨은 순간이동하고, 때린 쪽(찌)은 살아 있는 엔티티가 아니라 복수 대상·처치 공적이 되지 않는다.
fn hit_entity(srv: &mut Server, h: &Hook, e: i32) -> bool {
    if let Some(i) = srv.players.iter().position(|p| p.eid == e) {
        // wn.a(ow, float) 700행: 플레이어는 0 피해면 false — 맞은 표시도 넉백도 없다
        let name = srv.players[i].name.clone();
        let json = format!("{{\"translate\":\"death.attack.thrown\",\"with\":[\"{name}\"]}}");
        return crate::tick::hurt_ex(srv, i, 0.0, &json, true).is_some();
    }
    let from = DVec3::new(h.x, h.y, h.z);
    let src = crate::mob::living::Source::Arrow { shooter: None, player: false, kind: None };
    crate::mob::living::hurt_mob(srv, e, 0.0, src, Some(from), None)
}

/// ur.l(): 당긴다. 3 = 엔티티, 1 = 물고기, 2 = 땅, 0 = 없음
pub fn retrieve(srv: &mut Server, i: usize) -> i32 {
    let Some(k) = owner_hook(srv, i) else { return 0 };
    let mut h = HOOKS.with(|v| v.borrow_mut().remove(k));
    let peid = srv.players[i].eid;
    let mut ret = 0;
    if let Some(e) = h.hooked {
        let (px, py, pz) = (srv.players[i].x, srv.players[i].y, srv.players[i].z);
        let dx = px - h.x;
        let dy = py - h.y;
        let dz = pz - h.z;
        let d = (dx * dx + dy * dy + dz * dz).sqrt();
        let (vx, vy, vz) = (dx * 0.1, dy * 0.1 + d * 0.08, dz * 0.1);
        if let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == e) {
            m.b.vel.x += vx;
            m.b.vel.y += vy;
            m.b.vel.z += vz;
        } else if let Some(p) = srv.players.iter().position(|p| p.eid == e) {
            // 정품 ur.l() 은 c.v·w·x 를 직접 더한다 (addVelocity 가 아니라 ai 플래그가 안 서므로
            // 트래커가 S12 를 보내지 않는다) — 서버 속도만 바뀌고 클라에는 아무것도 안 간다.
            // 참고: 1.8.9 는 0 피해에 false 라 플레이어는 애초에 걸리지 않는다 (hit_entity).
            let v = &mut srv.players[p].vel;
            v.x += vx;
            v.y += vy;
            v.z += vz;
        }
        ret = 3;
    } else if h.biting > 0 {
        let (px, py, pz) = (srv.players[i].x, srv.players[i].y, srv.players[i].z);
        let dx = px - h.x;
        let dy = py - h.y;
        let dz = pz - h.z;
        let d = (dx * dx + dy * dy + dz * dz).sqrt();
        if crate::ver::current().v19() {
            // ---- fix12s-mob ---- 1.12 acf.j(): 전리품 표 gameplay/fishing (행운 = 바다의 행운 + generic.luck), 아이템마다
            // 속도 y = dy×0.1 + sqrt(거리)×0.08 (rk.a(float) 를 거리에 한 번 더) → 경험치 구슬 rand(6)+1 → 물고기면 stat.fishCaught
            let held = srv.players[i].inv.held_item().cloned();
            let luck = enchant::level(held.as_ref(), LUCK_OF_THE_SEA) as f32 + crate::v1122::fish12::player_luck(srv, i);
            for item in crate::v1122::fish12::loot(&mut h.rng, luck) {
                let fish = matches!(item.id, 349 | 350);
                let dist = (d as f32).sqrt() as f64;
                entity::spawn_item_motion(srv, h.x, h.y, h.z, item, dx * 0.1, dy * 0.1 + dist * 0.08, dz * 0.1);
                let xp = h.rng.next_int_n(6) + 1;
                crate::xp::spawn_orb(srv, px, py + 0.5, pz + 0.5, xp);
                if fish {
                    srv.add_stat(i, "stat.fishCaught", 1);
                }
            }
            ret = 1;
        } else {
        let item = result(srv, &mut h.rng, i);
        entity::spawn_item_motion(srv, h.x, h.y, h.z, item, dx * 0.1, dy * 0.1 + d * 0.08, dz * 0.1);
        // pp EntityXPOrb(플레이어 자리, rand(6)+1)
        let xp = h.rng.next_int_n(6) + 1;
        crate::xp::spawn_orb(srv, px, py + 0.5, pz + 0.5, xp);
        ret = 1;
        }
    } else if h.in_ground {
        ret = 2;
    }
    h.removed = true;
    destroy(srv, h.eid);
    let _ = peid;
    ret
}

/// ur.m() getFishingResult
fn result(srv: &mut Server, rng: &mut JRand, i: usize) -> Item {
    let held = srv.players[i].inv.held_item().cloned();
    let luck = enchant::level(held.as_ref(), LUCK_OF_THE_SEA);
    let lure = enchant::level(held.as_ref(), LURE);
    let (junk, treasure) = chances(luck, lure);
    let mut f = srv.randf();
    if f < junk {
        return pick(rng, &JUNK);
    }
    f -= junk;
    if f < treasure {
        return pick(rng, &TREASURE);
    }
    pick(rng, &FISH)
}

/// aci.z / aci.A
pub const LUCK_OF_THE_SEA: i16 = 61;
pub const LURE: i16 = 62;

fn damage_rod(srv: &mut Server, i: usize, n: i32) {
    if n <= 0 {
        return;
    }
    let p = &mut srv.players[i];
    if p.creative() {
        return;
    }
    let held = p.inv.held;
    let Some(it) = &mut p.inv.main[held] else { return };
    if it.id != ROD {
        return;
    }
    let broke = enchant::with_rng(|r| enchant::damage_item(it, n, false, r));
    if broke {
        p.inv.main[held] = None;
    }
    srv.send_slot(i, 36 + held as i16);
}

// ───────── 틱 (ur.t_) ─────────

pub fn tick(srv: &mut Server) {
    let mut hooks = HOOKS.with(|h| std::mem::take(&mut *h.borrow_mut()));
    for h in hooks.iter_mut() {
        step(srv, h);
    }
    hooks.retain(|h| !h.removed);
    HOOKS.with(|v| {
        let mut v = v.borrow_mut();
        let mut newer = std::mem::take(&mut *v);
        hooks.append(&mut newer);
        *v = hooks;
    });
}

fn owner<'a>(srv: &'a Server, eid: i32) -> Option<&'a crate::player::Player> {
    srv.players.iter().find(|p| p.eid == eid)
}

fn step(srv: &mut Server, h: &mut Hook) {
    // pk.t_()/ur.t_(): 던진 사람이 죽었거나 낚싯대가 없거나 32칸 넘게 떨어지면 사라진다
    let (ok, held, (px, py, pz)) = match owner(srv, h.owner) {
        Some(p) => (
            !p.dead && p.health > 0.0 && !p.spectator(),
            p.inv.held_item().is_some_and(|it| it.id == ROD),
            (p.x, p.y, p.z),
        ),
        None => (false, false, (0.0, 0.0, 0.0)),
    };
    if !ok || !held || (h.x - px).powi(2) + (h.y - py).powi(2) + (h.z - pz).powi(2) > 1024.0 {
        h.removed = true;
        destroy(srv, h.eid);
        return;
    }
    // 걸린 엔티티는 그 자리에 매달린다 (this.c.aR().b + this.c.K * 0.8)
    if let Some(e) = h.hooked {
        let pos = srv.mobs.list.iter().find(|m| m.eid == e && !m.removed).map(|m| (m.b.pos.x, m.b.bb.min.y, m.b.bb.max.y, m.b.pos.z));
        let pos = pos.or_else(|| {
            srv.players.iter().find(|p| p.eid == e && !p.dead).map(|p| (p.x, p.y, p.y + 1.8, p.z))
        });
        if let Some((x, min_y, max_y, z)) = pos {
            h.x = x;
            h.y = min_y + (max_y - min_y) * 0.8;
            h.z = z;
            h.prev_yaw = h.yaw;
            h.prev_pitch = h.pitch;
            if !h.spawned {
                spawn_packet(srv, h);
                h.spawned = true;
            } else if srv.tick % 5 == 0 {
                teleport(srv, h);
            }
            return;
        }
        h.hooked = None;
    }
    if h.shake > 0 {
        h.shake -= 1;
    }
    if h.in_ground {
        let s = srv.world.get(h.tile.0, h.tile.1, h.tile.2);
        if s == h.in_state {
            h.life += 1;
            if h.life == 1200 {
                h.removed = true;
                destroy(srv, h.eid);
            }
            return;
        }
        h.in_ground = false;
        h.vx *= h.rng.next_float() as f64 * 0.2;
        h.vy *= h.rng.next_float() as f64 * 0.2;
        h.vz *= h.rng.next_float() as f64 * 0.2;
        h.life = 0;
        h.ticks = 0;
    } else {
        h.ticks += 1;
    }
    let from = (h.x, h.y, h.z);
    let mut to = (h.x + h.vx, h.y + h.vy, h.z + h.vz);
    let block = crate::bow::ray_blocks_as(srv, from, to, false);
    if let Some((_, q)) = block {
        to = q;
    }
    // 엔티티 후보: 상자 + 이동 + 1, ad() 인 것 (던진 사람은 5틱 전까지 제외), 0.3 넓힌 상자와 가장 가까운 교점
    let ent = pick_entity(srv, h, from, to);
    if let Some(e) = ent {
        // ur.t_ 241행: `☃xxx.d.a(ow.a(this, this.b), 0.0F)` 가 true 일 때만 걸린다 (this.c = entityHit).
        // 0 피해라 플레이어(wn.a 700행: amount == 0 → false)는 걸리지도 넉백도 없다. 몹은 pr.a 가
        // 0 피해에도 빨간 깜빡임·넉백(속도 절반 + 0.4, 방향은 찌 자리)을 한다.
        if hit_entity(srv, h, e) {
            h.hooked = Some(e);
        }
    } else if let Some((p, _)) = block {
        h.tile = p;
        h.in_state = srv.world.get(p.0, p.1, p.2);
        h.in_ground = true;
        h.shake = 0;
        return;
    }
    // this.d(v,w,x)
    let mut body = Body::new(h.x, h.y, h.z, 0.25, 0.25);
    body.vel = crate::mob::phys::DVec3::new(h.vx, h.vy, h.vz);
    body.move_entity(&srv.world, h.vx, h.vy, h.vz);
    h.x = body.pos.x;
    h.y = body.pos.y;
    h.z = body.pos.z;
    h.vx = body.vel.x;
    h.vy = body.vel.y;
    h.vz = body.vel.z;
    let target_yaw = (h.vx.atan2(h.vz) * 180.0 / std::f64::consts::PI) as f32;
    let flat = (h.vx * h.vx + h.vz * h.vz).sqrt();
    let target_pitch = (h.vy.atan2(flat) * 180.0 / std::f64::consts::PI) as f32;
    while target_pitch - h.prev_pitch < -180.0 {
        h.prev_pitch -= 360.0;
    }
    while target_pitch - h.prev_pitch >= 180.0 {
        h.prev_pitch += 360.0;
    }
    while target_yaw - h.prev_yaw < -180.0 {
        h.prev_yaw -= 360.0;
    }
    while target_yaw - h.prev_yaw >= 180.0 {
        h.prev_yaw += 360.0;
    }
    h.pitch = h.prev_pitch + (target_pitch - h.prev_pitch) * 0.2;
    h.yaw = h.prev_yaw + (target_yaw - h.prev_yaw) * 0.2;
    h.prev_pitch = h.pitch;
    h.prev_yaw = h.yaw;

    // 물 비율 (상자 5조각)
    let mut water = 0.0;
    let (x0, x1) = (h.x - 0.125, h.x + 0.125);
    let (y0, y1) = (h.y, h.y + 0.25);
    let (z0, z1) = (h.z - 0.125, h.z + 0.125);
    for k in 0..5 {
        let a = y0 + (y1 - y0) * k as f64 / 5.0;
        let b = y0 + (y1 - y0) * (k + 1) as f64 / 5.0;
        if water_in(srv, (x0, a, z0), (x1, b, z1)) {
            water += 0.2;
        }
    }
    if water > 0.0 {
        fishing_tick(srv, h);
    }
    let mut drag = 0.92f64;
    if body.in_water {
        drag = 0.5;
    }
    let d = water * 2.0 - 1.0;
    h.vy += 0.04 * d;
    if water > 0.0 {
        drag *= 0.9;
        h.vy *= 0.8;
    }
    h.vx *= drag;
    h.vy *= drag;
    h.vz *= drag;
    // 추적: 처음/5틱마다 S18
    if !h.spawned {
        spawn_packet(srv, h);
        h.spawned = true;
    } else if srv.tick % 5 == 0 {
        let now = ((h.x * 32.0).floor() as i32, (h.y * 32.0).floor() as i32, (h.z * 32.0).floor() as i32);
        if now != h.sent {
            teleport(srv, h);
        }
    }
}

/// 입질 단계에서 일어난 일 (소리·입자는 부르는 쪽이)
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Bite {
    None,
    /// 물고기가 다가오는 중 (거품)
    Bubbles,
    /// 입질 시작 (splash, av = 10..30)
    Splash,
}

/// ur.t_ 의 물속 입질 상태 기계: av(biting) → ax(bite) → aw(wait) → 새 aw
fn bite_step(h: &mut Hook, n: i32, lure: i32) -> Bite {
    if h.biting > 0 {
        h.biting -= 1;
        if h.biting <= 0 {
            h.wait = 0;
            h.bite = 0;
        }
        Bite::None
    } else if h.bite > 0 {
        h.bite -= n;
        if h.bite <= 0 {
            h.vy -= 0.2;
            h.biting = 10 + h.rng.next_int_n(21);
            Bite::Splash
        } else {
            Bite::Bubbles
        }
    } else if h.wait > 0 {
        h.wait -= n;
        if h.wait <= 0 {
            h.fish_angle = h.rng.next_int_n(360) as f32;
            h.bite = 20 + h.rng.next_int_n(61);
        }
        Bite::Bubbles
    } else {
        h.wait = 100 + h.rng.next_int_n(801);
        h.wait -= lure * 20 * 5;
        Bite::None
    }
}

/// ur.t_ 의 물속 입질 (n = 1/2, aw → ax → av)
fn fishing_tick(srv: &mut Server, h: &mut Hook) {
    let pos = (h.x.floor() as i32, h.y.floor() as i32, h.z.floor() as i32);
    let mut n = 1;
    if h.rng.next_float() < 0.25 && can_lightning_strike(srv, pos) {
        n = 2;
    }
    if h.rng.next_float() < 0.5 && !can_see_sky(srv, pos) {
        n -= 1;
    }
    let lure = enchant::level(srv.players.iter().find(|p| p.eid == h.owner).and_then(|p| p.inv.held_item()), LURE);
    match bite_step(h, n, lure) {
        Bite::Splash => {
            let pitch = 1.0 + (h.rng.next_float() - h.rng.next_float()) * 0.4;
            crate::mob::sound(srv, "random.splash", h.x, h.y, h.z, 0.25, pitch);
        }
        _ => {}
    }
    if h.biting > 0 {
        h.vy -= (h.rng.next_float() * h.rng.next_float() * h.rng.next_float()) as f64 * 0.2;
    }
}

fn can_see_sky(srv: &Server, (x, y, z): (i32, i32, i32)) -> bool {
    match srv.world.chunks.get(&(x >> 4, z >> 4)) {
        Some(c) => y >= c.height[(((z & 15) << 4) | (x & 15)) as usize],
        None => false,
    }
}

/// adm.C canLightningStrike: 비 + 하늘 보임 + 강수 높이 이하 + 바이옴 비
fn can_lightning_strike(srv: &Server, (x, y, z): (i32, i32, i32)) -> bool {
    if !crate::weather::is_raining(srv) || !can_see_sky(srv, (x, y, z)) {
        return false;
    }
    let Some(b) = srv.world.chunks.get(&(x >> 4, z >> 4)).map(|c| c.biome(x & 15, z & 15)) else { return false };
    if b == 0xFF {
        return false;
    }
    biome_can_rain(b)
}

/// BiomeGenBase.canRain (enableSnow/temp<0.15 이면 비 안 옴). data/biome189.json 의 rain/temp
pub(crate) fn biome_can_rain(id: u8) -> bool {
    let t = biome_table();
    match t.get(id as usize) {
        Some(&(temp, rain)) => rain > 0.0 && temp >= 0.15,
        None => false,
    }
}

fn biome_table() -> &'static Vec<(f32, f32)> {
    static T: std::sync::OnceLock<Vec<(f32, f32)>> = std::sync::OnceLock::new();
    T.get_or_init(|| {
        let v: serde_json::Value = serde_json::from_str(include_str!("../../../data/biome189.json")).expect("biome189.json");
        v.as_array()
            .unwrap()
            .iter()
            .map(|b| (b["temp"].as_f64().unwrap_or(0.5) as f32, b["rain"].as_f64().unwrap_or(0.0) as f32))
            .collect()
    })
}

/// 상자 안에 물(8/9)이 있는가 (pk.d 의 handleMaterialAcceleration 과 같은 칸 범위)
fn water_in(srv: &Server, min: (f64, f64, f64), max: (f64, f64, f64)) -> bool {
    for x in min.0.floor() as i32..(max.0 + 1.0).floor() as i32 {
        for y in min.1.floor() as i32..(max.1 + 1.0).floor() as i32 {
            for z in min.2.floor() as i32..(max.2 + 1.0).floor() as i32 {
                if (0..256).contains(&y) && matches!(srv.world.get(x, y, z) >> 4, 8 | 9) {
                    return true;
                }
            }
        }
    }
    false
}

/// ur.t_ 의 엔티티 맞히기 (상자 + 이동 + 1, 0.3 넓힌 상자, 가장 가까운 교점)
fn pick_entity(srv: &Server, h: &Hook, from: (f64, f64, f64), to: (f64, f64, f64)) -> Option<i32> {
    let (lo, hi) = (h.x - 0.125, h.x + 0.125);
    let (ly, hy) = (h.y, h.y + 0.25);
    let (lz, hz) = (h.z - 0.125, h.z + 0.125);
    let ex = |lo: f64, hi: f64, v: f64| if v < 0.0 { (lo + v - 1.0, hi + 1.0) } else { (lo - 1.0, hi + v + 1.0) };
    let (bx0, bx1) = ex(lo, hi, h.vx);
    let (by0, by1) = ex(ly, hy, h.vy);
    let (bz0, bz1) = ex(lz, hz, h.vz);
    let touches = |b: [f64; 6]| b[3] > bx0 && b[0] < bx1 && b[4] > by0 && b[1] < by1 && b[5] > bz0 && b[2] < bz1;
    let mut best: Option<(i32, f64)> = None;
    let mut consider = |eid: i32, b: [f64; 6]| {
        if !touches(b) {
            return;
        }
        if eid == h.owner && h.ticks < 5 {
            return;
        }
        if let Some(q) = crate::bow::aabb_clip((b[0] - 0.3, b[1] - 0.3, b[2] - 0.3, b[3] + 0.3, b[4] + 0.3, b[5] + 0.3), from, to) {
            let d = ((q.0 - from.0).powi(2) + (q.1 - from.1).powi(2) + (q.2 - from.2).powi(2)).sqrt();
            if best.is_none_or(|(_, bd)| d < bd || bd == 0.0) {
                best = Some((eid, d));
            }
        }
    };
    for p in srv.players.iter() {
        if !p.joined || p.dead || p.spectator() {
            continue;
        }
        consider(p.eid, p.bb6());
    }
    for m in srv.mobs.list.iter() {
        if m.removed {
            continue;
        }
        let bb = m.b.bb;
        consider(m.eid, [bb.min.x, bb.min.y, bb.min.z, bb.max.x, bb.max.y, bb.max.z]);
    }
    for (eid, bb) in crate::end::boxes(srv).into_iter().chain(crate::fireball::boxes(srv)) {
        consider(eid, [bb.min.x, bb.min.y, bb.min.z, bb.max.x, bb.max.y, bb.max.z]);
    }
    best.map(|b| b.0)
}

// ───────── 패킷 ─────────

fn spawn_packet(srv: &Server, h: &Hook) {
    let mut o = Out::id(0x0E);
    let ang = |f: f32| (f * 256.0 / 360.0) as i32 as i8;
    o.varint(h.eid).u8(90).i32((h.x * 32.0).floor() as i32).i32((h.y * 32.0).floor() as i32).i32((h.z * 32.0).floor() as i32).i8(ang(h.pitch)).i8(ang(h.yaw)).i32(h.owner);
    let v = |x: f64| (x.clamp(-3.9, 3.9) * 8000.0) as i16;
    o.i16(v(h.vx)).i16(v(h.vy)).i16(v(h.vz));
    srv.broadcast(o);
}

fn teleport(srv: &Server, h: &mut Hook) {
    let ang = |f: f32| (f * 256.0 / 360.0) as i32 as i8;
    let mut o = Out::id(0x18);
    o.varint(h.eid).i32((h.x * 32.0).floor() as i32).i32((h.y * 32.0).floor() as i32).i32((h.z * 32.0).floor() as i32).i8(ang(h.yaw)).i8(ang(h.pitch)).bool(false);
    srv.broadcast(o);
    h.sent = ((h.x * 32.0).floor() as i32, (h.y * 32.0).floor() as i32, (h.z * 32.0).floor() as i32);
}

fn destroy(srv: &Server, eid: i32) {
    let mut o = Out::id(0x13);
    o.varint(1).varint(eid);
    srv.broadcast(o);
}

pub fn send_all_to(srv: &Server, i: usize) {
    HOOKS.with(|v| {
        for h in v.borrow().iter() {
            let mut o = Out::id(0x0E);
            let ang = |f: f32| (f * 256.0 / 360.0) as i32 as i8;
            o.varint(h.eid).u8(90).i32((h.x * 32.0).floor() as i32).i32((h.y * 32.0).floor() as i32).i32((h.z * 32.0).floor() as i32).i8(ang(h.pitch)).i8(ang(h.yaw)).i32(h.owner);
            let v = |x: f64| (x.clamp(-3.9, 3.9) * 8000.0) as i16;
            o.i16(v(h.vx)).i16(v(h.vy)).i16(v(h.vz));
            srv.players[i].conn.send(o);
        }
    });
}

/// 차원 바꿔 끼우기 (dim.rs)
#[derive(Default)]
pub struct Stash(Vec<Hook>);
pub fn swap_dim(s: &mut Stash) {
    HOOKS.with(|h| std::mem::swap(&mut *h.borrow_mut(), &mut s.0));
}

/// 시험용: 훅 하나 지우기
pub fn clear() {
    HOOKS.with(|h| h.borrow_mut().clear());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chances_follow_luck_and_lure() {
        let (j, t) = chances(0, 0);
        assert!((j - 0.1).abs() < 1e-6 && (t - 0.05).abs() < 1e-6);
        let (j, t) = chances(3, 2);
        assert!((j - (0.1 - 0.075 - 0.02)).abs() < 1e-6);
        assert!((t - (0.05 + 0.03 - 0.02)).abs() < 1e-6);
        // 행운 3, 미끼 3 → 쓰레기 0(음수는 0), 보물 0.05
        let (j, t) = chances(3, 3);
        assert!(j <= 1e-6 && (t - 0.05).abs() < 1e-6);
    }

    #[test]
    fn result_tables_have_vanilla_items() {
        // world.rand 자리에 고정값을 넣을 수 없어 pick 만 직접 확인
        let mut rng = JRand::new(7);
        let junk = pick(&mut rng, &JUNK);
        assert!(JUNK.iter().any(|t| t.0 == junk.id));
        let fish = pick(&mut rng, &FISH);
        assert_eq!(fish.id, 349);
        assert!((0..=3).contains(&fish.damage));
        let treasure = pick(&mut rng, &TREASURE);
        assert!(TREASURE.iter().any(|t| t.0 == treasure.id));
        // 책 보물은 403 + StoredEnchantments, 손상 아이템은 0 < damage <= 0.25*max
        for _ in 0..50 {
            let it = pick(&mut rng, &TREASURE);
            if it.id == 403 {
                assert!(it.tag.as_ref().is_some_and(|t| t.has("StoredEnchantments")));
            }
            if it.id == 261 || it.id == 346 {
                let max = crate::block::item(it.id as i32).unwrap().max_damage;
                assert!(it.damage > 0 && it.damage as i32 <= (0.25 * max as f32) as i32);
            }
        }
        for _ in 0..50 {
            let it = pick(&mut rng, &JUNK);
            if it.id == 301 || it.id == 346 {
                let max = crate::block::item(it.id as i32).unwrap().max_damage;
                assert!(it.damage > 0 && it.damage as i32 <= (0.9 * max as f32) as i32);
            }
            if it.id == 351 {
                assert_eq!(it.count, 10);
            }
        }
    }

    #[test]
    fn bite_cycle_wait_bite_biting() {
        let mut h = blank(1, 0.0, 0.0, 0.0, 0.0, 0.0);
        h.rng = JRand::new(3);
        assert_eq!(bite_step(&mut h, 1, 0), Bite::None);
        assert!((100..=900).contains(&h.wait), "aw {}", h.wait);
        let wait = h.wait;
        // 미끼 0: 같은 씨앗이면 aw 가 100..900
        let mut h2 = blank(1, 0.0, 0.0, 0.0, 0.0, 0.0);
        h2.rng = JRand::new(3);
        bite_step(&mut h2, 1, 3);
        assert_eq!(h2.wait, wait - 300, "미끼 × 100틱");
        // aw → ax
        let mut guard = 0;
        while h.wait > 0 {
            bite_step(&mut h, 1, 0);
            guard += 1;
            assert!(guard < 1000);
        }
        assert!((20..=80).contains(&h.bite), "ax {}", h.bite);
        // ax → av (splash)
        let mut splash = false;
        guard = 0;
        while h.biting == 0 {
            if bite_step(&mut h, 1, 0) == Bite::Splash {
                splash = true;
            }
            guard += 1;
            assert!(guard < 100);
        }
        assert!(splash, "splash 소리");
        assert!((10..=30).contains(&h.biting), "av {}", h.biting);
        // av 가 0 이 되면 aw·ax 를 0 으로 (다음 틱 새로)
        guard = 0;
        while h.biting > 0 {
            bite_step(&mut h, 1, 0);
            guard += 1;
            assert!(guard < 100);
        }
        assert_eq!((h.wait, h.bite), (0, 0));
    }

    #[test]
    fn hook_shot_matches_constructor() {
        let mut h = blank(1, 0.0, 0.0, 0.0, 0.0, 0.0);
        h.vx = 0.0;
        h.vy = 0.0;
        h.vz = 0.4;
        let mut rng = JRand::new(1);
        // gaussian 3번을 소비한 뒤 속도 크기 1.5
        shoot(&mut h, &mut rng, 1.5, 1.0);
        let len = (h.vx * h.vx + h.vy * h.vy + h.vz * h.vz).sqrt();
        assert!((len - 1.5).abs() < 0.05, "속도 크기 {len}");
    }

    // ───────── 찌가 엔티티에 닿을 때 (ur.t_ 241행 / ur.l) ─────────

    fn add_player(srv: &mut crate::server::Server, x: f64, y: f64, z: f64) -> (usize, std::sync::mpsc::Receiver<crate::conn::Msg>) {
        let (conn, rx) = crate::conn::Conn::test();
        let eid = 1 + srv.players.len() as i32;
        let mut p = crate::player::Player::new(eid, format!("p{eid}"), eid as u128, conn);
        p.joined = true;
        p.x = x;
        p.y = y;
        p.z = z;
        p.on_ground = true;
        srv.players.push(p);
        (srv.players.len() - 1, rx)
    }

    fn s12(rx: &std::sync::mpsc::Receiver<crate::conn::Msg>) -> Option<(f64, f64, f64)> {
        let mut out = None;
        while let Ok(crate::conn::Msg::Packet(b)) = rx.try_recv() {
            if b[0] != 0x12 {
                continue;
            }
            let mut i = 1;
            while b[i] & 0x80 != 0 {
                i += 1;
            }
            i += 1;
            let r = |j: usize| i16::from_be_bytes([b[j], b[j + 1]]) as f64 / 8000.0;
            out = Some((r(i), r(i + 2), r(i + 4)));
        }
        out
    }

    /// 찌 (0.5, 4.5, 0) 이 +z 로 0.5 움직여 소 (0.5, 4.0, 1.0) 의 넓힌 상자 (z 0.25..1.75) 에 닿는다
    fn setup(tag: &str) -> (crate::server::Server, usize, Hook) {
        let mut srv = crate::server::test_server(tag, 2);
        let (i, _rx) = add_player(&mut srv, 0.5, 4.0, 0.5);
        // 손에 낚싯대 (없으면 찌가 사라진다)
        let slot = srv.players[i].inv.held;
        srv.players[i].inv.main[slot] = Some(Item::new(ROD, 1, 0));
        let owner = srv.players[i].eid;
        let mut h = blank(owner, 0.5, 4.5, 0.0, 0.0, 0.0);
        h.vx = 0.0;
        h.vy = 0.0;
        h.vz = 0.5;
        (srv, i, h)
    }

    /// 몹: 0 피해 attackEntityFrom 이라도 pr.a 가 넉백(속도 절반 + 0.4, 방향은 찌 자리)을 하고 걸린다.
    /// 소 (0.5,4,1) ← 찌 (0.5,4.5,0): 방향 (0, 0.4, 0.4) — dz = 0-1.0 = -1, f = 1
    #[test]
    fn hook_hit_knocks_mob_back_and_hooks() {
        let (mut srv, _i, mut h) = setup("fish-mob");
        let eid = crate::mob::summon(&mut srv, crate::mob::Kind::Cow, 0.5, 4.0, 1.0);
        step(&mut srv, &mut h);
        let m = srv.mobs.list.iter().find(|m| m.eid == eid).expect("cow");
        assert_eq!(h.hooked, Some(eid), "걸린다");
        assert_eq!(m.health, 10.0, "0 피해 — 체력 그대로");
        assert_eq!(m.hurt_resist, 20, "맞음 상태 (pr.a: aD=20)");
        assert!((m.b.vel.y - 0.4).abs() < 1e-7, "vy {:?}", m.b.vel);
        assert!((m.b.vel.z - 0.4).abs() < 1e-7, "vz {:?}", m.b.vel);
        assert!(m.b.vel.x.abs() < 1e-9, "vx {:?}", m.b.vel);
    }

    /// 플레이어: wn.a(ow,float) 700행 `if (amount == 0) return false` — 걸리지도, 넉백도, S12 도 없다
    #[test]
    fn hook_hit_on_player_does_nothing() {
        let (mut srv, _i, mut h) = setup("fish-player");
        let (k, rk) = add_player(&mut srv, 0.5, 4.0, 1.0);
        step(&mut srv, &mut h);
        assert_eq!(h.hooked, None, "플레이어는 안 걸린다");
        assert_eq!(srv.players[k].health, 20.0);
        assert_eq!(srv.players[k].hurt_time, 0, "맞음 상태 없음");
        assert!(s12(&rk).is_none(), "S12 없음");
        assert!(srv.players[k].vel == DVec3::ZERO, "속도 그대로 {:?}", srv.players[k].vel);
    }

    /// ur.l(): 걸린 엔티티를 당긴다 — c.v += dx*0.1, c.w += dy*0.1 + √d×0.08, c.x += dz*0.1 (반환 3)
    #[test]
    fn retrieve_pulls_hooked_mob_toward_angler() {
        let (mut srv, i, mut h) = setup("fish-pull");
        let eid = crate::mob::summon(&mut srv, crate::mob::Kind::Cow, 0.5, 4.0, 3.5);
        h.hooked = Some(eid);
        h.x = 0.5;
        h.y = 4.0;
        h.z = 3.5;
        HOOKS.with(|v| v.borrow_mut().push(h));
        let n = retrieve(&mut srv, i);
        assert_eq!(n, 3, "엔티티를 당김 (내구도 3)");
        // 낚시꾼 (0.5, 4.0, 0.5) − 찌 (0.5, 4.0, 3.5): dx=0, dy=0, dz=-3, d=3
        let m = srv.mobs.list.iter().find(|m| m.eid == eid).expect("cow");
        assert!((m.b.vel.x).abs() < 1e-9, "vx {:?}", m.b.vel);
        assert!((m.b.vel.y - 3.0 * 0.08).abs() < 1e-9, "vy {:?}", m.b.vel);
        assert!((m.b.vel.z - -3.0 * 0.1).abs() < 1e-9, "vz {:?}", m.b.vel);
        assert!(HOOKS.with(|v| v.borrow().is_empty()), "찌는 사라진다");
    }
}
