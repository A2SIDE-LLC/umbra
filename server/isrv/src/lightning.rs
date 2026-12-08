//! 번개 (정품 uv EntityLightningBolt, uu EntityWeatherEffect).
//! /summon LightningBolt(bm.java 40-42) 과 날씨 번개가 함께 쓴다.
//! 클라에는 S2C 0x2C Spawn Global Entity(type 1) 로 알린다 — 정품 EntityTrackerEntry 가
//! uu(EntityWeatherEffect)를 그 패킷으로 보낸다. 수명·불·피해는 전부 서버 쪽 uv.t_() 그대로다.
//!
//! 정품과 다른 점: uv 는 `adm.c(pk)`(spawnEntityInWorld)로 세계 엔티티 목록에 들어가지만
//! isrv 는 아이템·낙하 블록과 따로 `Server.bolts` 에 둔다 (같은 틱에 도는 것은 같다).
//! `uv.a`(long seed)는 서버에서 읽는 곳이 없어(클라가 자기 난수를 쓴다) 필드만 둔다.

use crate::proto::Out;
use crate::server::Server;

pub struct Bolt {
    pub eid: i32,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    /// uv.b: 2 에서 시작해 틱마다 1 씩 줄어든다 (0 이상이면 피해)
    life: i32,
    /// uv.a — 서버에서 읽지 않는다 (정품도 대입만 한다)
    #[allow(dead_code)]
    seed: i64,
    /// uv.c: 다시 번쩍일 횟수 (rand(3)+1)
    flashes: i32,
    /// uv.J() setDead
    removed: bool,
}

fn spawn_packet(b: &Bolt) -> Out {
    // SPacketSpawnGlobalEntity: id(varint), type(byte)=1(번개), x,y,z (1/32 칸)
    let mut o = Out::id(0x2C);
    o.varint(b.eid).u8(1).i32((b.x * 32.0).floor() as i32).i32((b.y * 32.0).floor() as i32).i32((b.z * 32.0).floor() as i32);
    o
}

/// uv.<init>(adm, x, y, z): 수명 2·번쩍임 rand(3)+1, doFireTick + 보통/어려움 + 주변 청크 로드면
/// 그 자리와 ±1 상자 네 곳에 불을 놓는다.
pub fn spawn(srv: &mut Server, x: f64, y: f64, z: f64) -> i32 {
    let eid = srv.mobs.alloc_eid();
    let seed = srv.mobs.rng().next_long();
    let flashes = srv.mobs.rng().next_int_n(3) + 1;
    let b = Bolt { eid, x, y, z, life: 2, seed, flashes, removed: false };
    // adm.a(cj, 10) isAreaLoaded: 21×21×21 칸이 걸친 청크가 전부 로드
    let (bx, by, bz) = (x.floor() as i32, y.floor() as i32, z.floor() as i32);
    let diff = srv.level.difficulty();
    if srv.level.rule_bool("doFireTick") && (diff == 2 || diff == 3) && area_loaded(srv, bx, by, bz, 10) {
        if is_air(srv, bx, by, bz) {
            crate::tick::set_block(srv, bx, by, bz, FIRE);
        }
        for _ in 0..4 {
            let px = bx + srv.mobs.rng().next_int_n(3) - 1;
            let py = by + srv.mobs.rng().next_int_n(3) - 1;
            let pz = bz + srv.mobs.rng().next_int_n(3) - 1;
            if is_air(srv, px, py, pz) {
                crate::tick::set_block(srv, px, py, pz, FIRE);
            }
        }
    }
    // le.c(pk) addWeatherEffect (le.java:711): sendToAllNear(x, y, z, 512.0, dim, S2C) — 거리² < 512²
    send_near(srv, x, y, z, 512.0, &spawn_packet(&b));
    srv.bolts.push(b);
    eid
}

fn is_air(srv: &Server, x: i32, y: i32, z: i32) -> bool {
    (0..256).contains(&y) && srv.world.get(x, y, z) >> 4 == 0
}

/// afi.ab 불 블록 (id 51, meta 0 = getDefaultState)
const FIRE: u16 = 51 << 4;

/// adm.a(cj, i) isAreaLoaded(pos, radius): 걸친 청크가 전부 로드.
/// 정품은 y 범위를 자르지 않고 `maxY >= 0 && minY < 256` 만 본다 (adm.a(int×7)).
fn area_loaded(srv: &Server, x: i32, y: i32, z: i32, r: i32) -> bool {
    if y + r < 0 || y - r >= 256 {
        return false;
    }
    for cx in ((x - r) >> 4)..=((x + r) >> 4) {
        for cz in ((z - r) >> 4)..=((z + r) >> 4) {
            if !srv.world.is_loaded(cx, cz) {
                return false;
            }
        }
    }
    true
}

/// uv.t_(): 첫 틱 소리(천둥·폭발) → 수명 감소 → 0 이상이면 3×6×3 상자 안 엔티티에 벼락
/// (pk.a(uv): lightningBolt 5 피해 + 불 8초)
pub fn tick(srv: &mut Server) {
    if srv.bolts.is_empty() {
        return;
    }
    let mut list = std::mem::take(&mut srv.bolts);
    for b in list.iter_mut() {
        if b.life == 2 {
            let p1 = 0.8 + srv.mobs.rng().next_float() * 0.2;
            let p2 = 0.5 + srv.mobs.rng().next_float() * 0.2;
            sound(srv, b.x, b.y, b.z, "ambient.weather.thunder", 10000.0, p1);
            sound(srv, b.x, b.y, b.z, "random.explode", 2.0, p2);
        }
        b.life -= 1;
        if b.life < 0 {
            // uv: this.b < -rand(10) 이면 다시 번쩍인다 (불만 놓고 수명 1)
            if b.flashes == 0 {
                b.removed = true;
            } else if b.life < -srv.mobs.rng().next_int_n(10) {
                b.flashes -= 1;
                b.life = 1;
                let (bx, by, bz) = (b.x.floor() as i32, b.y.floor() as i32, b.z.floor() as i32);
                let diff = srv.level.difficulty();
                if srv.level.rule_bool("doFireTick") && (diff == 2 || diff == 3) && area_loaded(srv, bx, by, bz, 10) && is_air(srv, bx, by, bz) {
                    crate::tick::set_block(srv, bx, by, bz, FIRE);
                }
            }
        }
        if b.life >= 0 {
            strike(srv, b);
        }
    }
    list.retain(|b| !b.removed);
    srv.bolts = list;
}

/// adm.b(this, aug) 안의 엔티티에 pk.a(uv)
fn strike(srv: &mut Server, b: &Bolt) {
    let (x, y, z) = (b.x, b.y, b.z);
    let (x0, x1) = (x - 3.0, x + 3.0);
    let (y0, y1) = (y - 3.0, y + 6.0 + 3.0);
    let (z0, z1) = (z - 3.0, z + 3.0);
    let inside = |px: f64, py: f64, pz: f64, w: f64, h: f64| px + w > x0 && px - w < x1 && py + h > y0 && py < y1 && pz + w > z0 && pz - w < z1;
    for i in 0..srv.players.len() {
        let p = &srv.players[i];
        if p.dead || !p.joined || !inside(p.x, p.y, p.z, 0.3, 1.8) {
            continue;
        }
        let name = p.name.clone();
        let json = format!("{{\"translate\":\"death.attack.lightningBolt\",\"with\":[\"{name}\"]}}");
        crate::tick::hurt(srv, i, 5.0, &json, true);
        // pk.a(uv): this.i++ (불) → 0 이 되면 setFire(8)
        let p = &mut srv.players[i];
        p.fire += 1;
        if p.fire == 0 {
            set_fire_player(p, 8);
        }
    }
    let eids: Vec<i32> = srv.mobs.list.iter().filter(|m| inside(m.b.pos.x, m.b.pos.y, m.b.pos.z, m.b.width as f64 / 2.0, m.b.height as f64)).map(|m| m.eid).collect();
    for eid in eids {
        // tt.a(uv) 돼지 → 좀비 피그맨 · wi.a(uv) 주민 → 마녀 (pk.a(uv) 를 덮어써 피해·불 없음) · vn.a(uv) 크리퍼 충전
        let kind = srv.mobs.list.iter().find(|m| m.eid == eid).map(|m| (m.kind, m.removed));
        match kind {
            Some((_, true)) | None => continue,
            Some((crate::mob::Kind::Pig, _)) | Some((crate::mob::Kind::Villager, _)) => {
                convert_struck(srv, eid);
                continue;
            }
            _ => {}
        }
        crate::mob::living::hurt_mob(srv, eid, 5.0, crate::mob::living::Source::Lightning, None, None);
        if let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == eid && m.kind == crate::mob::Kind::Creeper) {
            // ac.b(17, 1) powered
            if let crate::mob::Extra::Creeper { powered, .. } = &mut m.x {
                *powered = true;
            }
            m.meta_dirty = true;
        }
        if let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == eid) {
            m.fire += 1;
            if m.fire == 0 {
                crate::mob::living::set_fire(m, 8);
            }
        }
    }
}

/// 돼지(tt) → 좀비 피그맨(vw, 금 검, onInitialSpawn 없음) · 주민(wi) → 마녀(wd, onInitialSpawn 있음).
/// 자리·방향·인공지능 끔·이름표를 옮기고 옛 몹은 사라짐(J setDead)
fn convert_struck(srv: &mut Server, eid: i32) {
    use crate::mob::Kind;
    let Some(old) = srv.mobs.list.iter().find(|m| m.eid == eid) else { return };
    let (kind, x, y, z, yaw, pitch, no_ai, name) = (old.kind, old.b.pos.x, old.b.pos.y, old.b.pos.z, old.yaw, old.pitch, old.no_ai, old.custom_name.clone());
    let visible = old.nbt_extra.get("CustomNameVisible").cloned();
    let to = if kind == Kind::Pig { Kind::PigZombie } else { Kind::Witch };
    let seed = srv.mobs.rng().next_long();
    let mut m = crate::mob::Mob::new(to, x, y, z, seed);
    m.place(x, y, z, yaw, pitch);
    if to == Kind::PigZombie {
        m.equipment[0] = Some(crate::proto::Item::new(283, 1, 0));
    } else {
        crate::mob::spawn::on_initial_spawn(srv, &mut m);
    }
    m.no_ai = no_ai;
    if !name.is_empty() {
        m.custom_name = name;
        if let Some(v) = visible {
            m.nbt_extra.set("CustomNameVisible", v);
        }
    }
    crate::mob::add(srv, m);
    if let Some(o) = srv.mobs.list.iter_mut().find(|m| m.eid == eid) {
        o.removed = true;
    }
}

/// pk.e(int) setFire 의 플레이어 판 (acr.a 화염 보호만큼 덜)
fn set_fire_player(p: &mut crate::player::Player, secs: i32) {
    let mut j = secs * 20;
    let lvl = p.inv.armor.iter().map(|e| crate::enchant::level(e.as_ref(), crate::enchant::FIRE_PROTECTION)).max().unwrap_or(0);
    if lvl > 0 {
        j -= (j as f32 * (lvl as f32 * 0.15)).floor() as i32;
    }
    if p.fire < j {
        p.fire = j;
    }
}

fn sound(srv: &Server, x: f64, y: f64, z: f64, name: &str, vol: f32, pitch: f32) {
    let mut s = Out::id(0x29);
    s.string(name).i32((x * 8.0) as i32).i32((y * 8.0) as i32).i32((z * 8.0) as i32).f32(vol).u8(((pitch * 63.0) as i32).clamp(0, 255) as u8);
    // lb.a(String, x, y, z, 음량, 피치) WorldManager.playSound → sendToAllNear(d = 음량 > 1 ? 16×음량 : 16):
    // 천둥(10000)은 16만 칸, 폭발(2.0)은 32 칸 안만 듣는다
    let d = if vol > 1.0 { 16.0 * vol as f64 } else { 16.0 };
    send_near(srv, x, y, z, d, &s);
}

/// ServerConfigurationManager.sendToAllNear: 같은 차원(srv.players)에서 거리² < d²
fn send_near(srv: &Server, x: f64, y: f64, z: f64, d: f64, o: &Out) {
    for p in &srv.players {
        if p.joined && (p.x - x).powi(2) + (p.y - y).powi(2) + (p.z - z).powi(2) < d * d {
            p.conn.send_raw(o.0.clone());
        }
    }
}

/// 들어온 사람에게 지금 떠 있는 번개
pub fn send_all_to(srv: &Server, i: usize) {
    for b in &srv.bolts {
        srv.players[i].conn.send(spawn_packet(b));
    }
}

#[cfg(test)]
mod struck_tests {
    use super::*;
    use crate::mob::Kind;

    #[test]
    fn pig_villager_creeper_struck() {
        let mut s = crate::randtick::tests::overworld("bolt-conv");
        let pig = crate::mob::summon(&mut s, Kind::Pig, 0.5, 4.0, 0.5);
        let vil = crate::mob::summon(&mut s, Kind::Villager, 1.5, 4.0, 0.5);
        let cre = crate::mob::summon(&mut s, Kind::Creeper, 0.5, 4.0, 1.5);
        let b = Bolt { eid: 0, x: 0.5, y: 4.0, z: 0.5, life: 2, seed: 1, flashes: 1, removed: false };
        strike(&mut s, &b);
        let alive = |s: &Server, e: i32| s.mobs.list.iter().any(|m| m.eid == e && !m.removed);
        assert!(!alive(&s, pig) && !alive(&s, vil), "돼지·주민은 사라짐");
        let pz = s.mobs.list.iter().filter(|m| m.kind == Kind::PigZombie && !m.removed).collect::<Vec<_>>();
        assert_eq!(pz.len(), 1);
        assert_eq!(pz[0].equipment[0].as_ref().map(|i| i.id), Some(283), "금 검");
        assert_eq!(s.mobs.list.iter().filter(|m| m.kind == Kind::Witch && !m.removed).count(), 1);
        let c = s.mobs.list.iter().find(|m| m.eid == cre).unwrap();
        assert!(matches!(c.x, crate::mob::Extra::Creeper { powered: true, .. }), "충전 크리퍼");
        assert!(c.health < c.max_health(), "크리퍼는 5 피해도 받음");
    }
}
