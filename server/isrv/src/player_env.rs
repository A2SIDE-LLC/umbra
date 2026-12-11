//! 플레이어 주변 피해와 상태 (정품 lf.l() onUpdateEntity 가 부르는 pk.K / pr.K, lm 의 moveEntity 안 pk.Q · 불 닿음).
//! 정품 서버는 이 갈래를 C03 이동 패킷마다(lm.a(ip) → lf.l()) 돌린다 — isrv 도 player_phys::on_move_packet 에서 부른다.
//!
//! - pk.K: 불 시간(i) — 20 틱마다 onFire 1 (방어 무시), 용암(pk.ab) 이면 pk.M: lava 4 + 15초 불, 낙하 거리 ×0.5
//! - pr.K: 블록 속(pk.aj) inWall 1 · 물속 숨(pk.a(arm.h)) — 호흡 인챈트(pr.j) · 수중 호흡(pe.o) · 크리에이티브(bA.a) 면 줄지 않음,
//!   −20 이 되면 0 으로 하고 drown 2 · 물 밖이면 300 · 젖으면(pk.U) 불 끔
//! - pk.d 끝: pk.Q doBlockCollisions(선인장 afo cactus 1 · 가마솥 afr 불 끄기), 상자 안에 불·용암(adm.e) 이면 inFire 1 과
//!   불 세기(i++ → 0 이 되면 8초), 아니면 i ≤ 0 일 때 −20(wn.X), 젖은 채 타면 random.fizz 와 −20
//! - DataWatcher 0 (플래그: 1 탐 · 2 웅크림 · 8 달리기 · 16 먹기/쓰기 · 32 투명) 과 1 (숨, short) 이 바뀌면 S1C
//!   (EntityTrackerEntry 가 주변과 자기에게)
//!
//! 엔티티 난수(pk.V) 는 isrv 플레이어에 따로 없어 세계 난수를 쓴다 (호흡 인챈트·쉬익 소리 높이만 — 분포는 같음).

use crate::mob::blocks::{table, MAT_WATER};
use crate::mob::phys::{Aabb, Body};
use crate::proto::Out;
use crate::server::Server;

fn death(srv: &Server, i: usize, key: &str) -> String {
    format!("{{\"translate\":\"death.attack.{key}\",\"with\":[\"{}\"]}}", srv.players[i].name)
}

fn floor(v: f64) -> i32 {
    v.floor() as i32
}

/// ahv.b(int) getLiquidHeightPercent: 메타 8 이상(떨어지는 물) 은 0 으로 본다
pub fn liquid_height_percent(meta: i32) -> f32 {
    let m = if meta >= 8 { 0 } else { meta };
    (m + 1) as f32 / 9.0
}

/// wn.aS getEyeHeight: 1.62, 자는 중 0.2, 웅크리면 −0.08
fn eye_height(srv: &Server, i: usize) -> f32 {
    let mut f = if srv.players[i].sleeping { 0.2f32 } else { 1.62f32 };
    if srv.players[i].sneaking {
        f -= 0.08;
    }
    f
}

/// pk.a(arm.h) isInsideOfMaterial(water)
pub(crate) fn eyes_in_water(srv: &Server, i: usize) -> bool {
    let p = &srv.players[i];
    let d0 = p.y + eye_height(srv, i) as f64;
    let (x, y, z) = (floor(p.x), floor(d0), floor(p.z));
    let raw = srv.world.get(x, y, z);
    if table().info(raw).mat != MAT_WATER {
        return false;
    }
    let f = liquid_height_percent((raw & 15) as i32) - 0.11111111;
    let f1 = (y + 1) as f32 - f;
    d0 < f1 as f64
}

/// pk.aj isEntityInsideOpaqueBlock (afh.w = 재질이 막음 && 온전한 큐브). noClip(관전자) 은 거짓
fn inside_opaque(srv: &Server, i: usize) -> bool {
    let p = &srv.players[i];
    let t = table();
    let eye = eye_height(srv, i);
    let mut last = (i32::MIN, i32::MIN, i32::MIN);
    for k in 0..8 {
        let y = floor(p.y + (((k >> 0) % 2) as f32 - 0.5) as f64 * 0.1f32 as f64 + eye as f64);
        let x = floor(p.x + ((((k >> 1) % 2) as f32 - 0.5) * 0.6 * 0.8) as f64);
        let z = floor(p.z + ((((k >> 2) % 2) as f32 - 0.5) * 0.6 * 0.8) as f64);
        if (x, y, z) != last {
            last = (x, y, z);
            let info = t.info(srv.world.get(x, y, z));
            if info.mblocks && info.full {
                return true;
            }
        }
    }
    false
}

/// pk.U isWet: 물 안이거나 발·머리 칸에 비가 내림 (adm.C)
fn is_wet(srv: &Server, i: usize, in_water: bool) -> bool {
    let p = &srv.players[i];
    let (x, y, z) = (floor(p.x), floor(p.y), floor(p.z));
    in_water || crate::randtick::can_rain_at(srv, x, y, z) || crate::randtick::can_rain_at(srv, x, floor(p.y + 1.8), z)
}

/// ack.a(pk) 호흡(aci.h, 5) — 갑옷 가운데 가장 높은 단계
fn respiration(srv: &Server, i: usize) -> i32 {
    srv.players[i].inv.armor.iter().map(|e| crate::enchant::level(e.as_ref(), 5)).max().unwrap_or(0)
}

/// pk.e(int) setFire (acr.a 화염 보호만큼 덜)
pub fn set_fire(srv: &mut Server, i: usize, secs: i32) {
    let mut j = secs * 20;
    let lvl = srv.players[i].inv.armor.iter().map(|e| crate::enchant::level(e.as_ref(), crate::enchant::FIRE_PROTECTION)).max().unwrap_or(0);
    if lvl > 0 {
        j -= (j as f32 * (lvl as f32 * 0.15)).floor() as i32;
    }
    if srv.players[i].fire < j {
        srv.players[i].fire = j;
    }
}

fn alive(srv: &Server, i: usize) -> bool {
    let p = &srv.players[i];
    !p.dead && p.health > 0.0
}

/// lf.l() 안의 pk.K + pr.K (W handleWaterMovement 는 부르는 쪽이 먼저 — in_water 를 넘긴다)
pub fn base_tick(srv: &mut Server, i: usize, b: &mut Body) {
    // W: 물에 들면 불이 꺼진다 (this.i = 0)
    if b.in_water {
        srv.players[i].fire = 0;
    }
    // pk.K: 불 시간 (플레이어는 불에 안 타는 몸(ab) 이 아님)
    if srv.players[i].fire > 0 {
        if srv.players[i].fire % 20 == 0 {
            let j = death(srv, i, "onFire");
            crate::tick::hurt(srv, i, 1.0, &j, false);
        }
        srv.players[i].fire -= 1;
    }
    // pk.ab isInLava → pk.M: lava 4 + setFire(15), 그리고 낙하 거리 ×0.5
    if b.in_lava(&srv.world) {
        let j = death(srv, i, "lava");
        crate::tick::hurt(srv, i, 4.0, &j, true);
        set_fire(srv, i, 15);
        b.fall_distance *= 0.5;
        srv.players[i].fall *= 0.5;
    }
    // pk.K 끝 (서버): this.b(0, this.i > 0) — 불 깃발은 여기서만 정해진다
    srv.players[i].fire_flag = srv.players[i].fire > 0;
    // ── pr.K ──
    if alive(srv, i) && inside_opaque(srv, i) {
        let j = death(srv, i, "inWall");
        crate::tick::hurt(srv, i, 1.0, &j, false);
    }
    let god = srv.players[i].creative() || srv.players[i].spectator();
    if alive(srv, i) {
        if eyes_in_water(srv, i) {
            let breathing = crate::potion::has(srv, i, 13);
            if !breathing && !god {
                // pr.j decreaseAirSupply: 호흡 단계 n 이면 n/(n+1) 확률로 그대로
                let n = respiration(srv, i);
                let air = srv.players[i].air;
                let next = if n > 0 && srv.mobs.rng().next_int_n(n + 1) > 0 { air } else { air - 1 };
                srv.players[i].air = next;
                if next == -20 {
                    srv.players[i].air = 0;
                    // 거품 입자 8개는 클라 몫 (cy.e — 서버 adm.a 는 월드 리스너만, 패킷 없음)
                    let j = death(srv, i, "drown");
                    crate::tick::hurt(srv, i, 2.0, &j, false);
                }
            }
        } else {
            srv.players[i].air = 300;
        }
    }
    if alive(srv, i) && is_wet(srv, i, b.in_water) {
        srv.players[i].fire = 0;
    }
}

/// ---- sp18 ---- wn.t_ (EntityPlayer.onUpdate) 164: super.t_() 뒤 `if (this.at() && this.bA.a) this.N()` — 크리에이티브·관전
/// (disableDamage) 면 불을 끈다. 서버 at() = !ab && i > 0. lm.a(ip) 에서는 l() 안이라 moveEntity(불·용암 닿음 i++) 보다 먼저
pub fn extinguish_if_god(srv: &mut Server, i: usize) {
    let p = &mut srv.players[i];
    if p.fire > 0 && (p.creative() || p.spectator()) {
        p.fire = 0;
    }
}

/// adm.e(aug) isFlammableWithin: 상자에 불(51)·용암(10, 11) — 영역이 다 불러와 있을 때만
pub(crate) fn flammable_within(srv: &Server, bb: &Aabb) -> bool {
    let (x0, x1) = (floor(bb.min.x), floor(bb.max.x + 1.0));
    let (y0, y1) = (floor(bb.min.y), floor(bb.max.y + 1.0));
    let (z0, z1) = (floor(bb.min.z), floor(bb.max.z + 1.0));
    // adm.a(..., true) isAreaLoaded: y 가 0..256 과 겹치고 청크가 다 있음
    if y1 < 0 || y0 >= 256 {
        return false;
    }
    for cx in (x0 >> 4)..=(x1 >> 4) {
        for cz in (z0 >> 4)..=(z1 >> 4) {
            if !srv.world.is_loaded(cx, cz) {
                return false;
            }
        }
    }
    for x in x0..x1 {
        for y in y0..y1 {
            for z in z0..z1 {
                if matches!(srv.world.get(x, y, z) >> 4, 51 | 10 | 11) {
                    return true;
                }
            }
        }
    }
    false
}

fn sound(srv: &Server, i: usize, name: &str, vol: f32, pitch: f32) {
    let p = &srv.players[i];
    let mut s = Out::id(0x29);
    s.string(name).i32((p.x * 8.0) as i32).i32((p.y * 8.0) as i32).i32((p.z * 8.0) as i32).f32(vol).u8(((pitch * 63.0) as i32).clamp(0, 255) as u8);
    srv.broadcast(s);
}

/// pk.d moveEntity 끝: 밟기(afh.a(adm, cj, pk) — 레드스톤 광석만 무언가 함) → Q doBlockCollisions → 불 닿음.
/// `was_ground` = 옮기기 전 땅 (웅크림 모서리 깃발 = 땅 && 웅크림)
pub fn after_move(srv: &mut Server, i: usize, b: &Body, was_ground: bool) {
    // s_() = 날지 않음, 웅크림 모서리 아님, 탄 것 없음, 옮긴 뒤 땅 → floor(y − 0.2) 칸 블록을 밟음
    let p = &srv.players[i];
    if !p.flying && !(was_ground && p.sneaking) && p.vehicle.is_none() && b.on_ground {
        let (wx, wy, wz) = (floor(b.pos.x), floor(b.pos.y - 0.2f32 as f64), floor(b.pos.z));
        if matches!(srv.world.get(wx, wy, wz) >> 4, 73 | 74) {
            crate::clickable::redstone_ore(srv, wx, wy, wz);
        }
    }
    // ---- isrv12 ---- 1.12 vg.a(…) 밟기: ak() && (!땅 || !웅크림 || 플레이어 아님) && !탐 && 땅이면 aow.a(amu, et, vg).
    // 마그마(arw): 불에 안 타는 몸이 아니고 서리 걷기(alm.i — 부츠 인챈트 9)가 없으면 ur.e hotFloor 1.0 (불 피해 — 화염 저항이면 없음)
    if b.on_ground && !srv.players[i].sneaking && srv.players[i].vehicle.is_none() && !srv.players[i].flying {
        let (wx, wy, wz) = (floor(b.pos.x), floor(b.pos.y - 0.2f32 as f64), floor(b.pos.z));
        if srv.world.get(wx, wy, wz) >> 4 == crate::v1122::blocks::MAGMA {
            let frost = crate::enchant::level(srv.players[i].inv.armor[0].as_ref(), 9) > 0;
            if crate::v1122::blocks::magma_hurts(false, frost) {
                let j = death(srv, i, "hotFloor");
                crate::tick::hurt(srv, i, 1.0, &j, true);
            }
        }
    }
    // pk.Q: 상자를 0.001 줄인 칸들 (adm.a(cj, cj) isAreaLoaded)
    let (x0, y0, z0) = (floor(b.bb.min.x + 0.001), floor(b.bb.min.y + 0.001), floor(b.bb.min.z + 0.001));
    let (x1, y1, z1) = (floor(b.bb.max.x - 0.001), floor(b.bb.max.y - 0.001), floor(b.bb.max.z - 0.001));
    if y1 >= 0 && y0 < 256 {
        for x in x0..=x1 {
            for y in y0..=y1 {
                for z in z0..=z1 {
                    let raw = srv.world.get(x, y, z);
                    match raw >> 4 {
                        // afo: 선인장 1 (방어구 적용)
                        81 => {
                            let j = death(srv, i, "cactus");
                            crate::tick::hurt(srv, i, 1.0, &j, true);
                        }
                        // afr: 타는 엔티티가 물 높이 아래로 들어오면 불 끄고 물 한 칸 줄임
                        118 => {
                            let lvl = (raw & 3) as i32;
                            let top = y as f32 + (6.0 + 3.0 * lvl as f32) / 16.0;
                            if srv.players[i].fire > 0 && lvl > 0 && b.bb.min.y <= top as f64 {
                                srv.players[i].fire = 0;
                                crate::clickable::set_cauldron(srv, x, y, z, lvl - 1);
                            }
                        }
                        // ---- mods v5 3단계 ---- onEntityCollidedWithBlock
                        n if n >= crate::v5::block::BLOCK_FIRST => {
                            let eid = srv.players[i].eid;
                            crate::v5::logic::fire(srv, crate::v5::block::hook::ENTITY_INSIDE, x, y, z, raw, eid, 0);
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    let wet = is_wet(srv, i, b.in_water);
    if flammable_within(srv, &b.bb.shrink(0.001, 0.001, 0.001)) {
        // pk.f(int) dealFireDamage: inFire
        let j = death(srv, i, "inFire");
        crate::tick::hurt(srv, i, 1.0, &j, true);
        if !wet {
            srv.players[i].fire += 1;
            if srv.players[i].fire == 0 {
                set_fire(srv, i, 8);
            }
        }
    } else if srv.players[i].fire <= 0 {
        // wn.X fireResistance = 20
        srv.players[i].fire = -20;
    }
    if wet && srv.players[i].fire > 0 {
        let r = srv.mobs.rng();
        let pitch = 1.6 + (r.next_float() - r.next_float()) * 0.4;
        sound(srv, i, "random.fizz", 0.7, pitch);
        srv.players[i].fire = -20;
    }
}

/// DataWatcher 0 플래그 바이트 (pk.b(int, boolean))
pub fn flags(p: &crate::player::Player) -> i8 {
    let mut f = 0u8;
    // ---- sp18 ---- 깃발은 K 때 값(fire_flag). fire > 0 은 K 밖에서 붙은 불(화염 인챈트 등)을 바로 알리던 옛 동작 그대로
    if p.fire > 0 || p.fire_flag {
        f |= 1;
    }
    if p.sneaking {
        f |= 2;
    }
    if p.sprinting {
        f |= 8;
    }
    if p.using.is_some() {
        f |= 16;
        // ---- s1122 ---- 보조손 쓰는 중: 1.8.9 에 없는 비트 0x40 을 잠시 빌려 와이어(v1122::meta)가 손 상태 비트 2 로 바꾼다.
        // 1.8.9 서버에서는 using_off 가 늘 false 라 붙지 않는다
        if p.v12.using_off {
            f |= 0x40;
        }
    }
    if crate::potion::amplifier(p.eid, 14).is_some() {
        f |= 32;
    }
    // ---- s1122 ---- 발광(1.12 vb.x, 정품 vg.bv glowing 비트 6): 빌린 0x04 → v1122::meta 가 0x40 으로. 1.8.9 서버엔 24 번 효과가 없다
    if crate::potion::amplifier(p.eid, 24).is_some() {
        f |= 4;
    }
    // ---- s1122 ---- vp 깃발 7 겉날개 (1.8.9 에서 안 쓰는 비트, 1.8.9 서버에서는 늘 false)
    if p.v12.fall_flying {
        f |= 0x80u8;
    }
    f as i8
}

/// 바뀐 0·1 번 값을 S1C 로 (정품 EntityTrackerEntry.b: 주변 + 자기)
/// 이번에 S1C 를 보냈으면 true (lh.a: DataWatcher 가 바뀐 틱은 트래커 b() 가 돈다 — attr_sync::flush)
pub fn sync_meta(srv: &mut Server, i: usize) -> bool {
    let fx = crate::potion::active(srv, i);
    let (color, ambient) = crate::mob::effects::color_of(fx.iter());
    let now = (flags(&srv.players[i]), srv.players[i].air.clamp(i16::MIN as i32, i16::MAX as i32) as i16, color, ambient);
    // wn DataWatcher 17 흡수 (wn.m(float)) — 바뀌면 주변 + 자기에게 (ma EntityTrackerEntry.b → sendToTrackingAndSelf)
    let mut sent = false;
    let abs = srv.players[i].absorption;
    if srv.players[i].sent_absorption != Some(abs) {
        srv.players[i].sent_absorption = Some(abs);
        let mut m = Out::id(0x1C);
        m.varint(srv.players[i].eid).u8((3 << 5) | 17).f32(abs).u8(0x7F);
        // ---- isrvscale ---- lh.b(ff): 보는 사람 + 자기 (ptrack)
        crate::ptrack::send_watchers_and_self(srv, i, m);
        srv.players[i].trk.meta = true;
        sent = true;
    }
    let old = srv.players[i].sent_meta;
    if old == Some(now) {
        return sent;
    }
    srv.players[i].sent_meta = Some(now);
    let mut m = Out::id(0x1C);
    m.varint(srv.players[i].eid);
    if old.map(|o| o.0) != Some(now.0) {
        m.u8(0).i8(now.0);
    }
    if old.map(|o| o.1) != Some(now.1) {
        m.u8((1 << 5) | 1).i16(now.1);
    }
    // pr.B: 7 물약 색 (int), 8 은은함 (byte) — 다른 사람 몸에 물약 입자
    if old.map(|o| o.2) != Some(now.2) {
        m.u8((2 << 5) | 7).i32(now.2);
    }
    if old.map(|o| o.3) != Some(now.3) {
        m.u8(8).i8(now.3 as i8);
    }
    m.u8(0x7F);
    // ---- isrvscale ---- lh.b(ff): 보는 사람 + 자기 (ptrack). 바뀐 틱은 트래커 위치도 돈다 (H().a())
    crate::ptrack::send_watchers_and_self(srv, i, m);
    srv.players[i].trk.meta = true;
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn srv(tag: &str) -> Server {
        let mut s = crate::randtick::tests::overworld(tag);
        std::mem::forget(crate::randtick::tests::add_player(&mut s, 0.5, 4.0, 0.5));
        s
    }

    #[test]
    fn liquid_percent_matches_ahv() {
        assert_eq!(liquid_height_percent(0), 1.0 / 9.0);
        assert_eq!(liquid_height_percent(7), 8.0 / 9.0);
        assert_eq!(liquid_height_percent(8), 1.0 / 9.0, "떨어지는 물은 메타 0 과 같다");
    }

    #[test]
    fn fire_ticks_down_and_hurts_every_20() {
        let mut s = srv("env-fire");
        s.players[0].fire = 40;
        let mut b = Body::new(0.5, 4.0, 0.5, 0.6, 1.8);
        let mut hits = 0;
        for _ in 0..40 {
            let h = s.players[0].health;
            s.players[0].hurt_time = 0;
            base_tick(&mut s, 0, &mut b);
            if s.players[0].health < h {
                hits += 1;
            }
        }
        assert_eq!(s.players[0].fire, 0);
        assert_eq!(hits, 2, "40·20 일 때 두 번");
        assert_eq!(s.players[0].health, 18.0, "onFire 는 방어 무시 1씩");
    }

    #[test]
    fn drowning_counts_air_to_minus_20_then_2_damage() {
        let mut s = srv("env-drown");
        // 머리 칸(y=5) 과 발 칸을 물로
        for y in 4..7 {
            crate::tick::set_block_quiet(&mut s, 0, y, 0, 9 << 4);
        }
        s.players[0].air = 1;
        let mut b = Body::new(0.5, 4.0, 0.5, 0.6, 1.8);
        b.handle_water_movement(&s.world);
        for _ in 0..20 {
            base_tick(&mut s, 0, &mut b);
        }
        assert_eq!(s.players[0].air, -19);
        assert_eq!(s.players[0].health, 20.0);
        base_tick(&mut s, 0, &mut b);
        assert_eq!(s.players[0].air, 0, "−20 이 되면 0");
        assert_eq!(s.players[0].health, 18.0, "drown 2");
        // 물 밖이면 300
        for y in 4..7 {
            crate::tick::set_block_quiet(&mut s, 0, y, 0, 0);
        }
        let mut b = Body::new(0.5, 4.0, 0.5, 0.6, 1.8);
        b.handle_water_movement(&s.world);
        base_tick(&mut s, 0, &mut b);
        assert_eq!(s.players[0].air, 300);
    }

    #[test]
    fn creative_keeps_air() {
        let mut s = srv("env-crea");
        s.players[0].mode = 1;
        for y in 4..7 {
            crate::tick::set_block_quiet(&mut s, 0, y, 0, 9 << 4);
        }
        s.players[0].air = 100;
        let mut b = Body::new(0.5, 4.0, 0.5, 0.6, 1.8);
        b.handle_water_movement(&s.world);
        base_tick(&mut s, 0, &mut b);
        assert_eq!(s.players[0].air, 100, "크리에이티브: 물속이어도 줄지도 300 으로 돌지도 않음");
    }

    #[test]
    fn lava_hurts_4_and_sets_fire_300() {
        let mut s = srv("env-lava");
        crate::tick::set_block_quiet(&mut s, 0, 4, 0, 11 << 4);
        let mut b = Body::new(0.5, 4.0, 0.5, 0.6, 1.8);
        base_tick(&mut s, 0, &mut b);
        assert_eq!(s.players[0].health, 16.0);
        assert_eq!(s.players[0].fire, 300, "setFire(15) = 300 틱");
    }

    #[test]
    fn in_wall_damages_1() {
        let mut s = srv("env-wall");
        crate::tick::set_block_quiet(&mut s, 0, 5, 0, 1 << 4);
        let mut b = Body::new(0.5, 4.0, 0.5, 0.6, 1.8);
        base_tick(&mut s, 0, &mut b);
        assert_eq!(s.players[0].health, 19.0);
    }

    #[test]
    fn standing_in_fire_ignites_after_20_moves() {
        let mut s = srv("env-infire");
        crate::tick::set_block_quiet(&mut s, 0, 4, 0, 51 << 4);
        s.players[0].fire = -20;
        let b = Body::new(0.5, 4.0, 0.5, 0.6, 1.8);
        for k in 1..=19 {
            after_move(&mut s, 0, &b, false);
            assert_eq!(s.players[0].fire, -20 + k);
        }
        after_move(&mut s, 0, &b, false);
        assert_eq!(s.players[0].fire, 160, "0 이 되는 순간 setFire(8)");
        // 불 밖이면 탈 동안은 그대로, 다 타면 −20
        crate::tick::set_block_quiet(&mut s, 0, 4, 0, 0);
        after_move(&mut s, 0, &b, false);
        assert_eq!(s.players[0].fire, 160);
        s.players[0].fire = 0;
        after_move(&mut s, 0, &b, false);
        assert_eq!(s.players[0].fire, -20);
    }

    #[test]
    fn cactus_contact_hurts() {
        let mut s = srv("env-cactus");
        crate::tick::set_block_quiet(&mut s, 1, 4, 0, 81 << 4);
        // 선인장 충돌 상자 1/16 안쪽 — 플레이어 상자 끝이 x=1.0625 까지
        let b = Body::new(0.7625, 4.0, 0.5, 0.6, 1.8);
        after_move(&mut s, 0, &b, false);
        assert_eq!(s.players[0].health, 19.0);
    }

    #[test]
    fn flags_metadata_sent_once_per_change() {
        let mut s = srv("env-meta");
        sync_meta(&mut s, 0);
        let first = s.players[0].sent_meta;
        assert_eq!(first, Some((0, 300, 0, false)));
        s.players[0].sneaking = true;
        s.players[0].fire = 10;
        sync_meta(&mut s, 0);
        assert_eq!(s.players[0].sent_meta, Some((3, 300, 0, false)));
        // pr.B: 신속 I (8171462) 하나면 그 색, 은은하지 않음 / 신호기(은은함)만이면 DW8 1
        crate::potion::add(&mut s, 0, crate::potion::Effect { id: 1, amp: 0, dur: 100, ambient: false, particles: true });
        sync_meta(&mut s, 0);
        // abe.a 와 같은 float 계산 (색 / 255 / 1 × 255)
        let want = |c: i32| {
            let ch = |v: i32| ((v & 255) as f32 / 255.0 / 1.0 * 255.0) as i32;
            ch(c >> 16) << 16 | ch(c >> 8) << 8 | ch(c)
        };
        assert_eq!(s.players[0].sent_meta.map(|m| (m.2, m.3)), Some((want(8171462), false)));
        crate::potion::clear(&mut s, 0);
        crate::potion::add(&mut s, 0, crate::potion::Effect { id: 3, amp: 1, dur: 100, ambient: true, particles: true });
        sync_meta(&mut s, 0);
        // 성급함 II: 같은 색 두 번 더해 2 로 나눔
        let c = s.players[0].sent_meta.unwrap().2;
        let ch = |v: i32| (((v & 255) as f32 / 255.0 + (v & 255) as f32 / 255.0) / 2.0 * 255.0) as i32;
        let w = 14270531;
        assert_eq!(c, ch(w >> 16) << 16 | ch(w >> 8) << 8 | ch(w), "색 {c:#x}");
        assert!(s.players[0].sent_meta.unwrap().3, "모두 은은함");
    }
}
