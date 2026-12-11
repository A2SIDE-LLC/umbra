//! 아이템 쓰기: 먹기 (zs ItemFood + zr FoodStats.a(int,float)), 양동이 (yt ItemBucket), 부싯돌 (yn), 괭이 (zl),
//! 공격력 (aay ItemSword / aah ItemTool 의 attackDamage + 맨손 1), 갑옷 점수 (yj ArmorMaterial).

use crate::proto::{Item, Out};
use crate::server::Server;
use crate::tick;

/// (회복, 포만감 배율, 항상 먹을 수 있음)
pub(crate) fn food(id: i16) -> Option<(i32, f32, bool)> {
    // ---- mods v5 4단계 ---- v5 음식 (등록 데이터의 zs 회복·포만감 배율·늘 먹음)
    if let Some(f) = crate::v5::item::food(id as i32) {
        return Some(f);
    }
    Some(match id {
        260 => (4, 0.3, false),
        282 => (6, 0.6, false),
        297 => (5, 0.6, false),
        319 => (3, 0.3, false),
        320 => (8, 0.8, false),
        322 => (4, 1.2, true),
        349 => (2, 0.1, false),
        350 => (5, 0.6, false),
        357 => (2, 0.1, false),
        360 => (2, 0.3, false),
        363 => (3, 0.3, false),
        364 => (8, 0.8, false),
        365 => (2, 0.3, false),
        366 => (6, 0.6, false),
        367 => (4, 0.1, false),
        375 => (2, 0.8, false),
        391 => (3, 0.6, false),
        392 => (1, 0.3, false),
        393 => (5, 0.6, false),
        394 => (2, 0.3, false),
        396 => (6, 1.2, false),
        400 => (8, 0.3, false),
        411 => (3, 0.3, false),
        412 => (5, 0.6, false),
        413 => (10, 0.6, false),
        423 => (2, 0.3, false),
        424 => (6, 0.8, false),
        // ---- isrv12c ---- 1.12 ain: 432 코러스 열매 ahk(4, 0.3F).h() 늘 먹음 · 434 비트 aij(1, 0.6F) · 436 비트 수프 ahh(6) (0.6F)
        432 if crate::v1122::item::on() => (4, 0.3, true),
        434 if crate::v1122::item::on() => (1, 0.6, false),
        436 if crate::v1122::item::on() => (6, 0.6, false),
        _ => return None,
    })
}

pub fn attack_damage(held: Option<&Item>) -> f32 {
    let Some(h) = held else { return 1.0 };
    // ---- mods v5 4단계 ---- v5 도구: 정품 수정치 (za 「Tool modifier」 f + 재질 c() · aay 「Weapon modifier」 4 + c())
    if let Some(d) = crate::v5::item::def(h.id as i32) {
        return 1.0 + d.attack_bonus();
    }
    1.0 + match h.id {
        268 | 283 => 4.0,
        272 => 5.0,
        267 => 6.0,
        276 => 7.0,
        271 | 286 => 3.0,
        275 => 4.0,
        258 => 5.0,
        279 => 6.0,
        270 | 285 => 2.0,
        274 => 3.0,
        257 => 4.0,
        278 => 5.0,
        269 | 284 => 1.0,
        273 => 2.0,
        256 => 3.0,
        277 => 4.0,
        _ => 0.0,
    }
}

/// wn.f(pk) 846: `(float)this.a(vy.e).e()` — 플레이어 공격력 속성 (qh.g computeValue) 그대로:
/// 기본 1.0 (wn.java:63) + op0 수정자 합(든 무기 「Weapon/Tool modifier」, 나약함 pb.a = −0.5F×(L+1)) → op1 없음 →
/// op2 마다 ×(1 + 양) (힘 pb.a = 1.3×(L+1)) → qj 범위 0~2048 로 자름 (vy.e generic.attackDamage).
/// 미확인: 아이템 NBT AttributeModifiers(사용자 지정 수정자)는 안 읽는다
pub fn player_attack_damage(srv: &Server, i: usize, held: Option<&Item>) -> f32 {
    let eid = srv.players[i].eid;
    // attack_damage = 1.0 + 무기 수정치 (f32). 수정치는 정수이거나 v5 의 f32 라 f64 로 바꿔도 값이 같다
    let mut base = attack_damage(held) as f64;
    // pe.t 나약함 (18): op 0, pb.a(int, qd) = -0.5F * (amp + 1) (float 곱 → double)
    if let Some(amp) = crate::potion::amplifier(eid, 18) {
        base += (-0.5f32 * (amp + 1) as f32) as f64;
    }
    let mut v = base;
    // pe.g 힘 (5): op 2, pb.a(int, qd) = 1.3 * (amp + 1) (double)
    if let Some(amp) = crate::potion::amplifier(eid, 5) {
        v *= 1.0 + 1.3 * (amp + 1) as f64;
    }
    // qj.a(double): ns.a(v, 0.0, 2048.0)
    v.clamp(0.0, 2048.0) as f32
}

pub fn armor_points(id: i16) -> i32 {
    if !(298..=317).contains(&id) {
        return 0;
    }
    let kind = ((id - 298) / 4) as usize;
    let part = ((id - 298) % 4) as usize;
    // 가죽, 사슬, 철, 다이아, 금 × (머리, 몸, 다리, 발)
    const T: [[i32; 4]; 5] = [[1, 3, 2, 1], [2, 5, 4, 1], [2, 6, 5, 2], [3, 8, 6, 3], [2, 5, 3, 1]];
    T[kind][part]
}

/// aay ItemSword (나무 268·돌 272·철 267·다이아 276·금 283, v5 칼 포함)
pub fn is_sword(id: i16) -> bool {
    matches!(id, 267 | 268 | 272 | 276 | 283) || crate::v5::item::tool(id as i32).is_some_and(|t| t.kind == crate::v5::item::ToolKind::Sword)
}

/// zw.d(zx) getMaxItemUseDuration: 칼 aay·활 yt 72000, 음식 zs·물약 aai·우유 aaj 32
pub fn use_duration(held: Option<&Item>) -> u64 {
    match held {
        Some(h) if h.id == 261 || is_sword(h.id) => 72000,
        _ => 32,
    }
}

/// wn.bW() isBlocking: 쓰는 중(bS — g != null)이고 그 아이템의 e(zx) getItemUseAction 이 aba.d BLOCK (칼만)
pub fn is_blocking(p: &crate::player::Player) -> bool {
    p.using.is_some() && p.inv.held_item().is_some_and(|h| is_sword(h.id))
}

/// C08 face 255: 손에 든 것 쓰기 (lg.a(wn, adm, zx) tryUseItem)
pub fn use_item(srv: &mut Server, i: usize) {
    // lg.a(wn, adm, zx) 첫 줄: 관전 모드면 false
    if srv.players[i].spectator() {
        return;
    }
    let Some(held) = srv.players[i].inv.held_item().cloned() else { return };
    // ---- s1122 ---- 1.12.2 or.a(aed, amu, aip, ub) tryUseItem 첫 검사: 쿨다운 중인 아이템이면 PASS
    if crate::v1122::combat::on(srv) {
        if crate::v1122::combat::cooling(srv, i, held.id) {
            return;
        }
        // ain(ItemShield).a onItemRightClick: c(hand) setActiveHand → SUCCESS (쓰는 시간 72000, 막기는 vp.cO 5틱 뒤)
        if held.id == crate::v1122::shield::SHIELD {
            srv.players[i].using = Some(srv.tick);
            srv.players[i].v12.using_off = false;
            return;
        }
    }
    // ---- mods v5 4단계 ---- v5 아이템 use 훅 (onItemRightClick 자리 맨 앞, 1 = 모드가 처리 → 정품 쓰기·먹기 안 함)
    #[cfg(feature = "mods")]
    {
        let handled = crate::v5::srvitem::on_use(srv, i, &held);
        // ---- RTM-B ---- `using` 정의 (RTM ItemGun: 탄이 남았으면 setItemInUse) — 훅 앞 손상값으로 판정
        if crate::v5::srvitem::start_using(srv, i, &held) || handled {
            return;
        }
    }
    // ---- bug1165 ---- 1.16 쇠뇌(bkt.use)·삼지창(bnm.use) — bow/ranged16.rs
    if crate::bow::ranged16::use_item(srv, i, &held) {
        return;
    }
    // ---- ely165 ---- 1.16 blm.use / 1.12 aif.onItemRightClick: 활공 중 폭죽 = 붙은 로켓 (firework.rs)
    if crate::firework::use_in_air(srv, i, &held) {
        return;
    }
    // 물약·우유 마시기 / 활 당기기 (potion.rs, bow.rs)
    if crate::potion::drinkable(&held) || crate::bow::can_draw(srv, i, &held) {
        srv.players[i].using = Some(srv.tick);
        srv.players[i].v12.using_off = false;
        return;
    }
    // 칼 (aay.a(zx, adm, wn) onItemRightClick): wn.a(zx, d(zx)) setItemInUse 72000 — 막기 (wn.bW)
    // ---- s1122 ---- 1.12.2 ajy 에 onItemRightClick 막기가 없다 (방패만 막는다)
    if is_sword(held.id) && !crate::v1122::combat::on(srv) {
        srv.players[i].using = Some(srv.tick);
        srv.players[i].v12.using_off = false;
        return;
    }
    // ---- fix12s-content ---- 1.12 ahd 보트 6종: 손 쓰기로 놓음
    if crate::v1122::item::on() && crate::boat::item_kind(held.id).is_some() {
        crate::v1122::boat::use_item(srv, i, held.id);
        return;
    }
    // 낚싯대 (zq.a — rs-trade)
    if held.id == crate::fishing::ROD {
        crate::fishing::use_rod(srv, i);
        return;
    }
    if let Some((_, _, always)) = food(held.id) {
        // ---- isrv12c ---- 1.12 or.a(aed, amu, aip, ub): 쿨다운 중인 아이템은 못 씀 (코러스 열매)
        if crate::v1122::combat::on(srv) && crate::v1122::combat::cooling(srv, i, held.id) {
            return;
        }
        let p = &srv.players[i];
        if p.creative() || always || p.food < 20 {
            srv.players[i].using = Some(srv.tick);
            srv.players[i].v12.using_off = false;
        }
        return;
    }
    match held.id {
        // 투척 물약 (aai.a: meta & 16384)
        373 if crate::potion::is_splash(held.damage as i32) => crate::potion_entity::throw_player(srv, i),
        // ---- fix12s-content ---- 1.12 잔류 물약 (aiy ItemLingeringPotion: 던지기는 투척과 같음)
        441 if crate::v1122::item::on() => crate::potion_entity::throw_player(srv, i),
        // ---- fix12s-content ---- 1.12 ahf 유리병: 드래곤 숨 구름 먼저
        374 if crate::v1122::item::on() && crate::v1122::cloud::try_bottle(srv, i) => {}
        // 엔더의 눈 던지기 (zj.a(zx, adm, wn) — end.rs)
        381 => crate::end::throw_eye(srv, i),
        // 던지는 것 (aaw 눈덩이 · zg 달걀 · zk 엔더 진주 · zl 경험치 병 — bow/snowball.rs)
        // 빈 지도 (zh.a)
        395 => crate::map::use_empty(srv, i),
        // 당근 낚싯대 (yw.a): 탄 돼지 가속
        398 => crate::mob::pig::use_stick(srv, i),
        332 => crate::bow::snowball::player_throw(srv, i, crate::bow::snowball::Throw::Snowball),
        344 => crate::bow::snowball::player_throw(srv, i, crate::bow::snowball::Throw::Egg),
        368 => {
            // ---- s1122 ---- 1.12.2 aig(ItemEnderPearl).a: 쿨다운 중이면 못 던짐, 던지면 aio.a(this, 20)
            if crate::v1122::combat::on(srv) {
                if crate::v1122::combat::cooling(srv, i, 368) {
                    return;
                }
                crate::v1122::combat::set_cooldown(srv, i, 368, 20);
            }
            crate::bow::snowball::player_throw(srv, i, crate::bow::snowball::Throw::Pearl)
        }
        384 => crate::bow::snowball::player_throw(srv, i, crate::bow::snowball::Throw::XpBottle),
        // 빈 양동이: 바라보는 첫 액체 원천을 퍼 올림
        325 => {
            if let Some((x, y, z, state)) = ray_liquid(srv, i) {
                // zy.a 양동이: adm.a(wn, cj) isBlockModifiable (보호·경계) 가 거짓이면 그대로
                if state & 15 == 0 && tick::modifiable(srv, i, x, z) {
                    let full = if matches!(state >> 4, 8 | 9) { 326 } else { 327 };
                    tick::set_block(srv, x, y, z, 0);
                    if !srv.players[i].creative() {
                        let p = &mut srv.players[i];
                        let h = p.inv.held;
                        let it = p.inv.main[h].as_mut().unwrap();
                        if it.count <= 1 {
                            p.inv.main[h] = Some(Item::new(full, 1, 0));
                        } else {
                            it.count -= 1;
                            if let Some(left) = p.inv.add(Item::new(full, 1, 0)) {
                                crate::entity::drop_from_player(srv, i, left, false);
                            }
                        }
                        srv.send_inventory(i);
                    }
                }
            }
        }
        // 물/용암 양동이 (yv.a onItemRightClick 의 찬 양동이 갈래) — 정품 yv 는 onItemUse 가 없어 블록 C08 에선 아무 일도 없고 여기서만 놓는다
        326 | 327 => full_bucket(srv, i, held.id),
        _ => {}
    }
}

/// zw.a(adm, wn, boolean useLiquids=false) getMovingObjectPositionFromPlayer: 눈(posY + aS())에서 5칸,
/// rayTraceBlocks(눈, 끝, false, true(상자 없는 것 무시), false)
fn player_ray_block(srv: &Server, i: usize) -> Option<((i32, i32, i32), u8)> {
    let p = &srv.players[i];
    let (ex, ey, ez) = p.eye();
    let (sin, cos) = (crate::mob::phys::mc_sin, crate::mob::phys::mc_cos);
    let pi = std::f32::consts::PI;
    let f2 = cos(-p.yaw * 0.017453292 - pi);
    let f3 = sin(-p.yaw * 0.017453292 - pi);
    let f4 = -cos(-p.pitch * 0.017453292);
    let f5 = sin(-p.pitch * 0.017453292);
    let (f6, f7) = (f3 * f4, f2 * f4);
    let d3 = 5.0;
    let to = (ex + f6 as f64 * d3, ey + f5 as f64 * d3, ez + f7 as f64 * d3);
    crate::bow::ray_blocks_face(srv, (ex, ey, ez), to, true).map(|(b, _, f)| (b, f))
}

/// yv.a(zx, adm, wn) 찬 양동이: 맞은 블록이 수정 가능(adm.a(wn, cj))하고, 면 너머 칸을 편집할 수 있으면(wn.a(cj, cq, zx)) 쏟는다.
/// 쏟았고 크리에이티브가 아니면 useItem 통계 + 빈 양동이. 소리는 없다 (네더 물 증발만 fizz)
fn full_bucket(srv: &mut Server, i: usize, id: i16) {
    let Some(((bx, by, bz), face)) = player_ray_block(srv, i) else { return };
    if !tick::modifiable(srv, i, bx, bz) {
        return;
    }
    let (dx, dy, dz) = crate::place::face_offset(face);
    let (x, y, z) = (bx + dx, by + dy, bz + dz);
    // wn.a(cj, cq, zx) canPlayerEdit: 모험(allowEdit 거짓)이면 칸.offset(면 반대) = 누른 블록이 든 것의 CanPlaceOn 에 있어야
    if srv.players[i].mode == 2 && !crate::dig::can_place_on(srv.players[i].inv.held_item(), srv.world.get(bx, by, bz) >> 4) {
        return;
    }
    let fluid = if id == 326 { 8 } else { 10 };
    if try_place_liquid(srv, x, y, z, fluid) && !srv.players[i].creative() {
        let name = if id == 326 { "water_bucket" } else { "lava_bucket" };
        srv.add_stat(i, &format!("stat.useItem.minecraft.{name}"), 1);
        let h = srv.players[i].inv.held;
        srv.players[i].inv.main[h] = Some(Item::new(325, 1, 0));
        srv.send_slot(i, 36 + h as i16);
    }
}

/// yv.a(adm, cj) tryPlaceContainedLiquid: 공기가 아니고 단단한 재질이면 거절. 네더(t.n() doesWaterVaporize)에 물이면
/// random.fizz 0.5 · 2.6 + (r − r) × 0.8 + largesmoke 8 (클라 몫 — 소리만 보냄). 아니면 단단하지 않고 액체도 아닌 것(풀·눈 등)은
/// adm.b(cj, true) destroyBlock(2001 + 떨굼) 하고 액체 기본 상태를 flag 3 으로. 놓는 소리는 없다
pub fn try_place_liquid(srv: &mut Server, x: i32, y: i32, z: i32, fluid: u16) -> bool {
    if !(0..256).contains(&y) {
        return false;
    }
    let s = srv.world.get(x, y, z);
    let m = crate::randtick::mat(s);
    let solid = crate::randtick::mat_solid(m);
    if s >> 4 != 0 && solid {
        return false;
    }
    if srv.world.dim == -1 && fluid == 8 {
        if crate::v1122::blocks::on() {
            crate::v1122::block_tick::emit_sizzle(srv, x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.5, 0.5, 0.5, 0.5, 8);
        } else {
            let pitch = 2.6 + (srv.randf() - srv.randf()) * 0.8;
            crate::mob::sound(srv, "random.fizz", x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.5, 0.5, pitch);
        }
        return true;
    }
    if !solid && !crate::randtick::mat_liquid(m) && s >> 4 != 0 {
        tick::break_block(srv, x, y, z, None, true);
    }
    tick::set_block(srv, x, y, z, fluid << 4);
    true
}

/// 눈에서 5칸, 0.05 간격으로 첫 액체 칸 (정품은 rayTraceBlocks(stopOnLiquid))
fn ray_liquid(srv: &Server, i: usize) -> Option<(i32, i32, i32, u16)> {
    let p = &srv.players[i];
    let (ex, ey, ez) = p.eye();
    let (yaw, pitch) = ((p.yaw as f64).to_radians(), (p.pitch as f64).to_radians());
    let d = (-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos());
    let mut t = 0.0;
    while t < 5.0 {
        let (x, y, z) = ((ex + d.0 * t).floor() as i32, (ey + d.1 * t).floor() as i32, (ez + d.2 * t).floor() as i32);
        let s = srv.world.get(x, y, z);
        if matches!(s >> 4, 8 | 9 | 10 | 11) {
            return Some((x, y, z, s));
        }
        if crate::block::row(s >> 4).blocks_move {
            return None;
        }
        t += 0.05;
    }
    None
}

/// 먹기 끝 (zs.b onItemUseFinish → zr.a(zs, zx))
pub fn finish_eating(srv: &mut Server, i: usize) {
    // ---- isrv12b ---- aip.a(amu, vp) onItemUseFinish → m.? consume_item (물약·음식)
    let before = srv.players[i].inv.held_item().cloned();
    if crate::potion::finish_drink(srv, i) {
        if let Some(b) = &before {
            crate::v1122::advance::consumed(srv, i, b);
        }
        return;
    }
    let Some(held) = srv.players[i].inv.held_item().cloned() else { return };
    let Some((heal, sat, _)) = food(held.id) else { return };
    crate::v1122::advance::consumed(srv, i, &held);
    let p = &mut srv.players[i];
    p.food = (p.food + heal).min(20);
    p.saturation = (p.saturation + heal as f32 * sat * 2.0).min(p.food as f32);
    let creative = p.creative();
    let h = p.inv.held;
    if !creative {
        let it = p.inv.main[h].as_mut().unwrap();
        it.count -= 1;
        if it.count <= 0 {
            // 버섯·토끼 스튜는 그릇을 돌려줌
            // ---- isrv12c ---- 1.12 비트 수프(436, ahh) 도
            p.inv.main[h] = if matches!(held.id, 282 | 413) || (held.id == 436 && crate::v1122::item::on()) { Some(Item::new(281, 1, 0)) } else { None };
        }
    }
    // S1A 9 = 먹기 끝 (클라 손 내림)
    let mut o = Out::id(0x1A);
    o.i32(p.eid).i8(9);
    p.conn.send(o);
    // zs.b: zr.a(zs, zx) 허기 다음 this.c(zx, adm, wn) onFoodEaten — 황금 사과 흡수·재생 등 (food_fx.rs)
    // ---- s1122 ---- 1.12.2 aik 황금 사과 수치
    if !(crate::v1122::combat::on(srv) && crate::v1122::combat::golden_apple(srv, i, &held)) {
        crate::food_fx::on_food_eaten(srv, i, &held);
    }
    srv.send_slot(i, 36 + h as i16);
    srv.send_health(i);
    // ---- isrv12c ---- ahk.a: 코러스 열매 순간이동 + 쿨다운 20
    if held.id == 432 && crate::v1122::item::on() {
        chorus_teleport(srv, i);
        crate::v1122::combat::set_cooldown(srv, i, 432, 20);
    }
}

/// ---- isrv12c ---- ahk.a(aip, amu, vp): 16번까지 x·z ±8 (nextDouble), y ±8 (nextInt(16)−8, 0..높이−1 자르기) 으로 vp.j 시도.
/// vp.j: 그 칸에서 아래로 막는 블록(awt.a().c()) 을 찾아 내려가고, 몸 상자가 아무것과 안 부딪고 액체가 없으면 성공.
/// 성공하면 옛 자리에 item.chorus_fruit.teleport (모두) + 새 자리 (본인 빼고 — aed.a(qe,f,f)), 입자는 서버가 안 보냄.
/// 근사: 난수는 플레이어 bR() 대신 서버 난수 (미확인 — 비트 일치 아님), 소리 분류는 와이어 고르기(정품 qg.h player).
pub fn chorus_teleport(srv: &mut Server, i: usize) {
    use crate::mob::blocks::{colliding_boxes, floor, table};
    use crate::mob::phys::{any_liquid, Aabb};
    let (ox, oy, oz) = (srv.players[i].x, srv.players[i].y, srv.players[i].z);
    let nd = |srv: &mut Server| (srv.rand() >> 11) as f64 / (1u64 << 53) as f64;
    for _ in 0..16 {
        let x = ox + (nd(srv) - 0.5) * 16.0;
        let y = (oy + ((srv.rand() % 16) as i32 - 8) as f64).clamp(0.0, 255.0);
        let z = oz + (nd(srv) - 0.5) * 16.0;
        let (bx, bz) = (floor(x), floor(z));
        if !srv.world.is_loaded(bx >> 4, bz >> 4) {
            continue;
        }
        let mut ny = y;
        let mut by = floor(y);
        let mut found = false;
        while !found && by > 0 {
            if table().info(srv.world.get(bx, by - 1, bz)).mblocks {
                found = true;
            } else {
                ny -= 1.0;
                by -= 1;
            }
        }
        if !found {
            continue;
        }
        let bb = Aabb::new(x - 0.3, ny, z - 0.3, x + 0.3, ny + 1.8, z + 0.3);
        let mut boxes = Vec::new();
        colliding_boxes(&srv.world, &bb, &mut boxes);
        if !boxes.is_empty() || any_liquid(&srv.world, &bb) {
            continue;
        }
        let (yaw, pitch) = (srv.players[i].yaw, srv.players[i].pitch);
        srv.teleport(i, Some((x, ny, z, yaw, pitch)));
        let snd = |x: f64, y: f64, z: f64| {
            let mut o = Out::id(0x29);
            o.string("item.chorus_fruit.teleport").i32((x * 8.0) as i32).i32((y * 8.0) as i32).i32((z * 8.0) as i32).f32(1.0).u8(63);
            o
        };
        srv.broadcast(snd(ox, oy, oz));
        for (k, p) in srv.players.iter().enumerate() {
            if k != i && p.joined {
                p.conn.send(snd(x, ny, z));
            }
        }
        break;
    }
}

/// 블록에 쓰는 아이템 (true = 처리함, 블록 놓기로 가지 않음)
pub fn use_on_block(srv: &mut Server, i: usize, held: &Item, x: i32, y: i32, z: i32, face: u8) -> bool {
    let (dx, dy, dz) = crate::place::face_offset(face);
    // ---- mods v5 4단계 ---- v5 아이템 use_on_block 훅 (onItemUse, 1 = 처리함). 훅이 없거나 0 이면 정품 기본(zw.a onItemUse = false)
    #[cfg(feature = "mods")]
    if crate::v5::srvitem::on_use_on_block(srv, i, held, x, y, z, face) {
        return true;
    }
    // 스폰 에그 (aax ItemMonsterPlacer)
    // ---- bug1165 ---- 1.16.5 새 몹 알 (확장 아이템) 도
    if held.id == 383 || crate::spawn_egg::ext_egg(held.id).is_some() {
        return crate::spawn_egg::use_on_block(srv, i, held, x, y, z, face);
    }
    match held.id {
        // ---- isrv12 ---- 1.12 ajn.a (ItemSpade onItemUse): 편집 가능 · 아래 면 아님 · 위 칸 공기 · 잔디(aox.c) 이면 흙길(aox.da) +
        // qf.gz item.shovel.flatten (1.0, 1.0) · 내구 1. 아니면 PASS (놓기로 이어짐 — 삽은 블록이 아니라 결국 아무 일 없음)
        256 | 269 | 273 | 277 | 284 if crate::v1122::item::on() => {
            if srv.players[i].mode == 3 || face == 0 || srv.world.get(x, y + 1, z) >> 4 != 0 || srv.world.get(x, y, z) >> 4 != 2 {
                return false;
            }
            let mut o = crate::proto::Out::id(0x29);
            o.string("item.shovel.flatten").i32(((x as f64 + 0.5) * 8.0) as i32).i32(((y as f64 + 0.5) * 8.0) as i32).i32(((z as f64 + 0.5) * 8.0) as i32).f32(1.0).u8(63);
            srv.broadcast(o);
            tick::set_block(srv, x, y, z, crate::v1122::blocks::GRASS_PATH << 4);
            wear(srv, i);
            true
        }
        // 부싯돌: 면 너머 공기에 불
        259 => {
            let (fx, fy, fz) = (x + dx, y + dy, z + dz);
            if srv.world.get(fx, fy, fz) >> 4 == 0 {
                tick::set_block(srv, fx, fy, fz, 51 << 4);
                wear(srv, i);
            }
            true
        }
        // 화염구 (zm.a onItemUse): 면 너머 칸 — wn.a(cj, cq, zx) 편집 가능해야, 공기면 item.fireCharge.use 소리 + 불, 하나 줄임 (크리에이티브 빼고)
        385 => {
            let (fx, fy, fz) = (x + dx, y + dy, z + dz);
            let p = &srv.players[i];
            // canPlayerEdit: 모험은 든 것의 CanPlaceOn 이 누른 블록을 허락해야, 관전은 안 됨
            if p.mode == 3 || p.mode == 2 && !crate::dig::can_place_on(Some(held), srv.world.get(x, y, z) >> 4) {
                return true;
            }
            if srv.world.get(fx, fy, fz) >> 4 == 0 {
                // zw.g 아이템 공용 난수 (정품 static Random) — isrv 는 서버 난수
                let pitch = (srv.randf() - srv.randf()) * 0.2 + 1.0;
                let mut o = crate::proto::Out::id(0x29);
                o.string("item.fireCharge.use").i32(((fx as f64 + 0.5) * 8.0) as i32).i32(((fy as f64 + 0.5) * 8.0) as i32).i32(((fz as f64 + 0.5) * 8.0) as i32).f32(1.0).u8((pitch * 63.0).clamp(0.0, 255.0) as u8);
                srv.broadcast(o);
                tick::set_block(srv, fx, fy, fz, 51 << 4);
            }
            if !srv.players[i].creative() {
                let h = srv.players[i].inv.held;
                if let Some(it) = &mut srv.players[i].inv.main[h] {
                    it.count -= 1;
                    if it.count <= 0 {
                        srv.players[i].inv.main[h] = None;
                    }
                }
                srv.send_slot(i, 36 + h as i16);
            }
            true
        }
        // 뼛가루 (ze.a onItemUse → ze.a(zx, adm, cj) applyBonemeal): 쓰이면 하나 줄고(크리에이티브는 lg 가 되돌림) S28 2005
        351 if held.damage == 15 => {
            if crate::bonemeal::apply(srv, x, y, z) {
                if !srv.players[i].creative() {
                    let h = srv.players[i].inv.held;
                    if let Some(it) = &mut srv.players[i].inv.main[h] {
                        it.count -= 1;
                        if it.count <= 0 {
                            srv.players[i].inv.main[h] = None;
                        }
                    }
                }
                let mut o = crate::proto::Out::id(0x28);
                o.i32(2005).pos(x, y, z).i32(0).bool(false);
                srv.broadcast(o);
            }
            true
        }
        // 엔더의 눈: 엔드 포탈 틀에 끼우기 (zj.a onItemUse — end.rs)
        381 => crate::end::eye_on_block(srv, i, x, y, z),
        // ---- fix12s-content ---- 1.12 엔드 수정 (ahz.a onItemUse)
        426 if crate::v1122::item::on() => crate::v1122::endfight::use_crystal_item(srv, i, x, y, z),
        // 괭이: 흙·잔디 위(그 위가 공기) → 농지 (zl.a)
        290..=294 => {
            let b = srv.world.get(x, y, z) >> 4;
            if face != 0 && srv.world.get(x, y + 1, z) >> 4 == 0 && (b == 2 || (b == 3 && srv.world.get(x, y, z) & 15 == 0)) {
                tick::set_block(srv, x, y, z, 60 << 4);
                wear(srv, i);
            }
            true
        }
        _ => false,
    }
}

pub(crate) fn wear(srv: &mut Server, i: usize) {
    if srv.players[i].creative() {
        return;
    }
    let p = &mut srv.players[i];
    let h = p.inv.held;
    let damaged = if let Some(it) = &mut p.inv.main[h] {
        let before = it.clone();
        let broken = crate::enchant::with_rng(|r| crate::enchant::damage_item(it, 1, false, r));
        let after_dmg = it.damage;
        if broken {
            p.inv.main[h] = None;
        }
        Some((before, after_dmg))
    } else {
        None
    };
    if let Some((before, after_dmg)) = damaged {
        crate::v1122::advance::on_item_damaged(srv, i, &before, after_dmg);
    }
    srv.send_slot(i, 36 + h as i16);
}

#[cfg(test)]
mod fire_charge_tests {
    use super::*;

    /// zm.a: 누른 면 너머 공기에 불, 하나 줄임. 모험은 CanPlaceOn 없으면 아무 일 없음
    #[test]
    fn fire_charge_lights_and_consumes() {
        for (mode, lit) in [(0, true), (2, false)] {
            let mut srv = crate::server::test_server(&format!("firecharge{mode}"), 2);
            let (conn, rx) = crate::conn::Conn::test();
            std::mem::forget(rx);
            let mut p = crate::player::Player::new(1, "a".into(), 1, conn);
            p.joined = true;
            p.mode = mode;
            p.inv.main[0] = Some(Item::new(385, 3, 0));
            srv.players.push(p);
            let held = srv.players[0].inv.main[0].clone().unwrap();
            assert!(use_on_block(&mut srv, 0, &held, 0, 3, 0, 1));
            assert_eq!(srv.world.get(0, 4, 0) >> 4 == 51, lit);
            let left = srv.players[0].inv.main[0].as_ref().map(|i| i.count);
            assert_eq!(left, Some(if lit { 2 } else { 3 }));
        }
    }
}

#[cfg(test)]
mod bucket_tests {
    use crate::conn::Msg;
    use crate::proto::Item;

    /// 받은 S29 소리 이름들
    fn sounds(rx: &std::sync::mpsc::Receiver<Msg>) -> Vec<String> {
        let mut v = Vec::new();
        while let Ok(m) = rx.try_recv() {
            if let Msg::Packet(b) = m {
                if b.first() == Some(&0x29) {
                    let n = b[1] as usize;
                    v.push(String::from_utf8_lossy(&b[2..2 + n]).to_string());
                }
            }
        }
        v
    }

    /// 정품 순서 (bda.a(bew, …) 블록 C08 → bda.a(wn, adm, zx) C08 255): 물·용암 양동이는 블록 C08 에선 아무 일 없고
    /// 255 에서 yv.a 가 놓는다 — 놓는 소리(S29 step.*/dig.*)가 없어야 한다
    #[test]
    fn bucket_places_on_use_item_without_place_sound() {
        for (id, fluid) in [(326i16, 8u16), (327, 10)] {
            let mut srv = crate::server::test_server(&format!("bucket-{id}"), 2);
            let (conn, rx) = crate::conn::Conn::test();
            let mut p = crate::player::Player::new(500, "t".into(), 500, conn);
            p.joined = true;
            p.x = 0.5;
            p.y = 4.0;
            p.z = 2.5;
            p.pitch = 90.0;
            p.on_ground = true;
            p.inv.main[0] = Some(Item::new(id, 1, 0));
            p.inv.held = 0;
            srv.players.push(p);
            // 블록 C08: 발밑 잔디 (0,3,2) 윗면
            crate::tick::place(&mut srv, 0, 0, 3, 2, 1, (0.5, 1.0, 0.5));
            assert_eq!(srv.world.get(0, 4, 2), 0, "블록 C08 만으로는 안 놓임 (yv 는 onItemUse 없음)");
            // C08 255
            crate::tick::place(&mut srv, 0, -1, -1, -1, 255, (0.0, 0.0, 0.0));
            assert_eq!(srv.world.get(0, 4, 2), fluid << 4, "yv.a → tryPlaceContainedLiquid");
            assert_eq!(srv.players[0].inv.main[0].as_ref().map(|it| it.id), Some(325), "빈 양동이");
            let s = sounds(&rx);
            eprintln!("[수치] 양동이 {id} 소리: {s:?}");
            assert!(!s.iter().any(|n| n.starts_with("step.") || n.starts_with("dig.")), "놓는 소리 없음: {s:?}");
        }
    }

    /// 단단한 칸은 거절, 풀(단단하지 않음·액체 아님)은 부수고 놓는다
    #[test]
    fn try_place_liquid_rules() {
        let mut srv = crate::server::test_server("liquid-rules", 2);
        crate::tick::set_block(&mut srv, 1, 4, 1, 1 << 4);
        assert!(!super::try_place_liquid(&mut srv, 1, 4, 1, 8));
        crate::tick::set_block(&mut srv, 2, 4, 1, (31 << 4) | 1);
        assert!(super::try_place_liquid(&mut srv, 2, 4, 1, 8));
        assert_eq!(srv.world.get(2, 4, 1), 8 << 4);
    }
}
