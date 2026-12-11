//! 디스펜서(23, agg BlockDispenser)·드로퍼(158, agk BlockDropper).
//!
//! - 신호가 올라가면 meta bit 8(triggered)을 세우고 4틱 뒤(agg.a tickRate=4) 발사한다.
//!   신호가 내려가면 bit 8 을 지운다 (agg.a(adm,cj,alz,afh)).
//! - 발사 동작표는 정품 등록표 그대로: kb.b() (화살·달걀·눈덩이·경험치 병·물약(투척만)·스폰 알·폭죽·화염구·보트·
//!   찬/빈 양동이·부싯돌·물감(뼛가루)·TNT·머리·호박) + yj(갑옷) + aad(수레). 없는 아이템은 cn 기본 동작(떨구기).
//!   모두 cn 하위라 끝에 S28 사건(1000 딸깍 / 1001 실패 / 1002 쏨 / 1009 화염구) + 2000 연기를 보낸다 (cn.a(ck, zx)).
//! - 드로퍼는 앞 컨테이너에 넣고(사건 없음), 못 넣으면 cn 으로 떨군다 (agk.f).
//! - 빈 디스펜서면 S28 1001 (agg.f).

use crate::container::tiles::{self, Pos};
use crate::proto::{Item, Out};
use crate::redstone_power as rp;
use crate::server::Server;
use crate::tick;

pub const DISPENSER: u16 = 23;
pub const DROPPER: u16 = 158;

/// adm.b(int, cj, int) playAuxSFX → S28 (클라 bfr.a 가 1000/1001/1002/1009 소리·2000 연기·2005 뼛가루 입자를 낸다)
fn block_event(srv: &Server, x: i32, y: i32, z: i32, event: i32) {
    world_event(srv, x, y, z, event, 0);
}

fn world_event(srv: &Server, x: i32, y: i32, z: i32, event: i32, data: i32) {
    let mut o = Out::id(0x28);
    o.i32(event).pos(x, y, z).i32(data).bool(false);
    srv.broadcast(o);
}

/// cn.a(ck, cq): 2000 연기, 자료 = 앞면 x + 1 + (z + 1) × 3
fn smoke(srv: &Server, x: i32, y: i32, z: i32, f: u8) {
    let (dx, _, dz) = rp::offset(f);
    world_event(srv, x, y, z, 2000, dx + 1 + (dz + 1) * 3);
}

/// 이웃이 바뀌었을 때 (agg.a(adm,cj,alz,afh))
pub fn neighbor_changed(srv: &mut Server, x: i32, y: i32, z: i32) {
    let s = srv.world.get(x, y, z);
    let id = s >> 4;
    if !matches!(id, DISPENSER | DROPPER) {
        return;
    }
    let powered = rp::is_block_powered(srv, x, y, z) || rp::is_block_powered(srv, x, y + 1, z);
    let triggered = s & 8 != 0;
    if powered && !triggered {
        tick::set_block(srv, x, y, z, s | 8);
        tick::schedule(srv, x, y, z, id, 4);
    } else if !powered && triggered {
        tick::set_block(srv, x, y, z, s & !8);
    }
}

/// 예약 틱 (agg.b updateTick). 예약한 블록과 다르면 건너뛴다.
pub fn scheduled(srv: &mut Server, x: i32, y: i32, z: i32, expected: u16) {
    let id = srv.world.get(x, y, z) >> 4;
    if id != expected {
        return;
    }
    if id == DISPENSER {
        fire(srv, x, y, z, false);
    } else if id == DROPPER {
        fire(srv, x, y, z, true);
    }
}

/// alc.m() getDispenseSlot: 비어 있지 않은 칸을 저수지 표본으로 무작위 선택
fn pick_slot(srv: &mut Server, p: Pos) -> Option<usize> {
    let kind = tiles::kind(p)?;
    let mut chosen = None;
    let mut n = 1u64;
    for k in 0..kind.size() {
        if tiles::get(p, k).is_some() {
            if srv.rand() % n == 0 {
                chosen = Some(k);
            }
            n += 1;
        }
    }
    chosen
}

fn facing(s: u16) -> u8 {
    (s & 7) as u8
}

/// 발사 (agg.f dispense / agk.f)
pub fn fire(srv: &mut Server, x: i32, y: i32, z: i32, dropper: bool) {
    let p = (x, y, z);
    let Some(_kind) = tiles::ensure(srv, p) else { return };
    let Some(slot) = pick_slot(srv, p) else {
        block_event(srv, x, y, z, 1001);
        return;
    };
    let Some(item) = tiles::get(p, slot) else { return };
    let s = srv.world.get(x, y, z);
    let f = facing(s);
    let (dx, dy, dz) = rp::offset(f);
    let target = (x + dx, y + dy, z + dz);
    let result: Option<Item>;
    if dropper {
        // agk.f: 앞에 인벤토리가 있으면 한 개 복사본을 넣어 보고, 들어가면 하나 줄인다 (소리·입자 없음).
        // 없으면 P = cn 기본 동작: 하나 떼어 떨구고 1000 + 2000
        if let Some(t) = crate::hopper::inventory_at(srv, target.0, target.1, target.2) {
            let side = Some(rp::opposite(f));
            let mut one = item.clone();
            one.count = 1;
            let r = if crate::hopper::put(&t, one, side).is_none() { one_less(&item) } else { Some(item.clone()) };
            store(p, slot, r);
            return;
        }
        drop_item(srv, x, y, z, f, item.clone());
        result = one_less(&item);
        block_event(srv, x, y, z, 1000);
        smoke(srv, x, y, z, f);
    } else {
        // agg.f: 동작이 더미를 받아 남은 더미를 돌려준다 (0 이하면 빈 칸). cn.a = b() → a(ck) 사건 → a(ck, cq) 연기
        let (r, event) = dispense_behavior(srv, x, y, z, f, slot, &item);
        result = r;
        block_event(srv, x, y, z, event);
        smoke(srv, x, y, z, f);
    }
    store(p, slot, result);
}

fn store(p: Pos, slot: usize, it: Option<Item>) {
    tiles::set(p, slot, it.filter(|i| i.count > 0));
    tiles::with(|t| {
        if let Some(ti) = t.map.get_mut(&p) {
            ti.dirty = true;
        }
    });
}

fn one_less(it: &Item) -> Option<Item> {
    let mut r = it.clone();
    r.count -= 1;
    if r.count <= 0 { None } else { Some(r) }
}

/// cn.a(adm, zx, 6, cq, cz) 기본 동작: 아이템 떨구기. 자리 = agg.a(ck) (가운데 + 0.7 × 앞면), y 는 위아래 면이면 −0.125
/// 아니면 −0.15625. 속도 = 앞면 × (r·0.1 + 0.2), y = 0.2, 셋 다 + 가우스 × 0.0075 × 6
fn drop_item(srv: &mut Server, x: i32, y: i32, z: i32, f: u8, mut item: Item) {
    let (dx, dy, dz) = rp::offset(f);
    item.count = 1;
    let (px, mut py, pz) = dispense_pos(x, y, z, f);
    if dy != 0 {
        py -= 0.125;
    } else {
        py -= 0.15625;
    }
    let mut r = crate::mob::rand::JRand::new(srv.rand() as i64);
    let v = r.next_double() * 0.1 + 0.2;
    let g = 0.0075f32 as f64 * 6.0;
    let vx = dx as f64 * v + r.next_gaussian() * g;
    let vy = 0.2f32 as f64 + r.next_gaussian() * g;
    let vz = dz as f64 * v + r.next_gaussian() * g;
    crate::entity::spawn_item_motion(srv, px, py, pz, item, vx, vy, vz);
}

/// agg.a(ck) getDispensePosition: 가운데 + 0.7 × 앞면
fn dispense_pos(x: i32, y: i32, z: i32, f: u8) -> (f64, f64, f64) {
    let (dx, dy, dz) = rp::offset(f);
    (x as f64 + 0.5 + 0.7 * dx as f64, y as f64 + 0.5 + 0.7 * dy as f64, z as f64 + 0.5 + 0.7 * dz as f64)
}

/// vj(adm, x + 0.5, y, z + 0.5, null) + "game.tnt.primed" 1.0 1.0 (엔티티 자리) — 블록 확인 없이 그 칸에
fn spawn_tnt(srv: &mut Server, x: i32, y: i32, z: i32) {
    crate::tnt::spawn(srv, x as f64 + 0.5, y as f64, z as f64 + 0.5, 80, None);
    crate::mob::sound(srv, "game.tnt.primed", x as f64 + 0.5, y as f64, z as f64 + 0.5, 1.0, 1.0);
}

/// 동작표 (kb.b · yj · aad). (남은 더미, S28 사건)
fn dispense_behavior(srv: &mut Server, x: i32, y: i32, z: i32, f: u8, slot: usize, item: &Item) -> (Option<Item>, i32) {
    let (dx, dy, dz) = rp::offset(f);
    let (tx, ty, tz) = (x + dx, y + dy, z + dz);
    let p = (x, y, z);
    let default = |srv: &mut Server| -> (Option<Item>, i32) {
        drop_item(srv, x, y, z, f, item.clone());
        (one_less(item), 1000)
    };
    // ka (투척물): agg.a 자리에 만들고 c(dx, dy + 0.1, dz, b(), a()) — 기본 세기 1.1·부정확 6, 물약·경험치 병은 ×1.25·×0.5
    let shot = (dx as f64, (dy as f32 + 0.1f32) as f64, dz as f64);
    match item.id {
        // zy.g 화살 (wq, pickup 1)
        // ---- fix12s-mob ---- 1.12 분광(439)·묻은 화살(440)도 (ok 등록 air.i·air.j)
        262 | 439 | 440 if item.id == 262 || crate::ver::current().v19() => {
            let (sx, sy, sz) = dispense_pos(x, y, z, f);
            crate::bow::dispense_arrow_item(srv, sx, sy, sz, shot.0, shot.1, shot.2, item);
            (one_less(item), 1002)
        }
        // zy.aP 달걀 (wz) · zy.aD 눈덩이 (wx)
        344 | 332 => {
            let k = if item.id == 344 { crate::bow::snowball::Throw::Egg } else { crate::bow::snowball::Throw::Snowball };
            crate::bow::snowball::dispense(srv, k, dispense_pos(x, y, z, f), shot, 1.1, 6.0);
            (one_less(item), 1002)
        }
        // zy.bK 경험치 병 (xb)
        384 => {
            crate::bow::snowball::dispense(srv, crate::bow::snowball::Throw::XpBottle, dispense_pos(x, y, z, f), shot, 1.1 * 1.25, 6.0 * 0.5);
            (one_less(item), 1002)
        }
        // zy.bz 물약: aai.f(손상값) 투척 물약이면 xc 를 쏘고, 마시는 물약은 cn 기본 동작(떨굼)
        373 => {
            if crate::potion::is_splash(item.damage as i32) {
                crate::potion_entity::dispense_item(srv, &item, dispense_pos(x, y, z, f), shot, 1.1 * 1.25, 6.0 * 0.5);
                (one_less(item), 1002)
            } else {
                default(srv)
            }
        }
        // zy.bJ 스폰 알: (가운데 x + 앞 x, 블록 y + 0.2, 가운데 z + 앞 z) 에 aax.a — 몹이 없어도 하나 줄고, 이름표면 이름
        383 => {
            let (px, py, pz) = (x as f64 + 0.5 + dx as f64, y as f64 + 0.2f32 as f64, z as f64 + 0.5 + dz as f64);
            // ---- ctab ---- 모드 몹 알
            if let Some((num, def)) = crate::spawn_egg::v5_egg(item.damage) {
                let eid = crate::v5::ent::spawn(srv, num, def, px, py, pz);
                crate::spawn_egg::name_mob(srv, eid, item);
            } else if let Some(k) = crate::mob::kinds::ALL.iter().copied().find(|k| k.net_id() as i16 == item.damage) {
                let eid = crate::mob::summon(srv, k, px, py, pz);
                if let Some(name) = display_name(item) {
                    if let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == eid) {
                        m.custom_name = name;
                        m.meta_dirty = true;
                    }
                }
            }
            (one_less(item), 1000)
        }
        // ---- bug1165 ---- 1.16.5 새 몹 알 (bou 의 DispenseItemBehavior — EntityType.spawn(…, 앞 칸, DISPENSER)): 같은 자리에 소환
        id if crate::spawn_egg::ext_egg(id).is_some() => {
            let (px, py, pz) = (x as f64 + 0.5 + dx as f64, y as f64 + 0.2f32 as f64, z as f64 + 0.5 + dz as f64);
            let k = crate::spawn_egg::ext_egg(id).unwrap();
            let eid = crate::mob::summon(srv, k, px, py, pz);
            crate::spawn_egg::name_mob(srv, eid, item);
            (one_less(item), 1000)
        }
        // zy.cb 폭죽 (wt): (가운데 x + 앞 x, 블록 y + 0.2, 가운데 z + 앞 z), 사건 1002
        401 => {
            let at = (x as f64 + 0.5 + dx as f64, y as f64 + 0.2f32 as f64, z as f64 + 0.5 + dz as f64);
            let seed = srv.rand() as i64;
            crate::firework::launch(srv, at, item.clone(), seed);
            (one_less(item), 1002)
        }
        // zy.bL 화염구 (ww): agg.a 자리 + 앞면 × 0.3, 가속 = 가우스 × 0.05 + 앞면, 사건 1009
        385 => {
            let (cx, cy, cz) = dispense_pos(x, y, z, f);
            let k = 0.3f32 as f64;
            let pos = (cx + dx as f64 * k, cy + dy as f64 * k, cz + dz as f64 * k);
            let mut r = crate::mob::rand::JRand::new(srv.rand() as i64);
            let acc = (r.next_gaussian() * 0.05 + dx as f64, r.next_gaussian() * 0.05 + dy as f64, r.next_gaussian() * 0.05 + dz as f64);
            let seed = srv.rand() as i64;
            crate::fireball::spawn_free(srv, true, pos, acc, seed);
            (one_less(item), 1009)
        }
        // zy.aE 보트 (ux): 가운데 + 앞면 × 1.125. 앞 칸이 물이면 +1, 공기이고 그 아래가 물이면 +0, 아니면 떨굼
        333 | 444..=448 if crate::boat::item_kind(item.id).is_some() => {
            let kind = crate::boat::item_kind(item.id).unwrap_or(0);
            let k = 1.125f32 as f64;
            let (bx, by, bz) = (x as f64 + 0.5 + dx as f64 * k, y as f64 + 0.5 + dy as f64 * k, z as f64 + 0.5 + dz as f64 * k);
            let here = srv.world.get(tx, ty, tz);
            let off = if crate::randtick::mat(here) == crate::mob::blocks::MAT_WATER {
                1.0
            } else if crate::randtick::mat(here) == b'a' && crate::randtick::mat(srv.world.get(tx, ty - 1, tz)) == crate::mob::blocks::MAT_WATER {
                0.0
            } else {
                return default(srv);
            };
            crate::boat::spawn_kind(srv, bx, by + off, bz, kind);
            (one_less(item), 1000)
        }
        // zy.ax/ay 물·용암 양동이: yv.a(adm, cj) tryPlaceContainedLiquid 되면 빈 양동이(수량 1), 아니면 떨굼
        326 | 327 => {
            let fluid = if item.id == 326 { 8 } else { 10 };
            if crate::items::try_place_liquid(srv, tx, ty, tz, fluid) {
                (Some(Item::new(325, 1, 0)), 1000)
            } else {
                default(srv)
            }
        }
        // zy.aw 빈 양동이: 앞 칸이 ahv(8~11) 원천(level 0) 이면 공기로 하고 찬 양동이. --수량 == 0 이면 바꾸고,
        // 아니면 발사기에 넣고(alc.a < 0 이면 안쪽 cn 으로 떨굼 — 그 cn 도 1000 + 2000)
        325 => {
            let st = srv.world.get(tx, ty, tz);
            let full = match st >> 4 {
                8 | 9 if st & 15 == 0 => 326,
                10 | 11 if st & 15 == 0 => 327,
                _ => return default(srv),
            };
            tick::set_block(srv, tx, ty, tz, 0);
            if item.count <= 1 {
                (Some(Item::new(full, 1, 0)), 1000)
            } else {
                tiles::set(p, slot, one_less(item));
                if !add_to(p, Item::new(full, 1, 0)) {
                    drop_item(srv, x, y, z, f, Item::new(full, 1, 0));
                    block_event(srv, x, y, z, 1000);
                    smoke(srv, x, y, z, f);
                }
                (tiles::get(p, slot), 1000)
            }
        }
        // zy.d 부싯돌: 앞 칸이 공기면 불 + 내구도 1 (다 닳으면 0), TNT 면 점화(내구도 안 닳음), 아니면 실패 1001
        259 => {
            let here = srv.world.get(tx, ty, tz) >> 4;
            if here == 0 {
                tick::set_block(srv, tx, ty, tz, 51 << 4);
                let mut it = item.clone();
                let broke = crate::enchant::with_rng(|r| crate::enchant::damage_item(&mut it, 1, false, r));
                (if broke { None } else { Some(it) }, 1000)
            } else if here == 46 {
                // afi.W.d(adm, cj, alz(explode=true)) → vj + 소리, 그리고 g(cj) 공기
                spawn_tnt(srv, tx, ty, tz);
                tick::set_block(srv, tx, ty, tz, 0);
                (Some(item.clone()), 1000)
            } else {
                (Some(item.clone()), 1001)
            }
        }
        // zy.aW 물감: 흰색(zd.a, 뼛가루 15) 이면 ze.a 성공 시 2005 · 1000, 실패 1001. 다른 색은 cn 기본 떨굼
        351 => {
            if item.damage != 15 {
                return default(srv);
            }
            if crate::bonemeal::apply(srv, tx, ty, tz) {
                world_event(srv, tx, ty, tz, 2005, 0);
                (one_less(item), 1000)
            } else {
                (Some(item.clone()), 1001)
            }
        }
        // zw.a(afi.W) TNT: 앞 칸에 vj (블록 확인 없음)
        46 => {
            spawn_tnt(srv, tx, ty, tz);
            (one_less(item), 1000)
        }
        // zy.bX 머리: 앞 칸이 공기이고 ajm.b(adm, cj, zx) — 위더 해골(1) · y ≥ 2 · 평화로움 아님 · 소울샌드 받침(ajm.l "   ","###","~#~")
        // 이면 바닥 해골(facing up, meta 1) + 타일(SkullType, Rot = 앞면.d().b() × 4) 놓고 ajm.a 위더 확인. 아니면 1001
        397 => {
            if srv.world.get(tx, ty, tz) >> 4 == 0 && wither_base(srv, item, tx, ty, tz) {
                tick::set_block(srv, tx, ty, tz, (144 << 4) | 1);
                let mut c = crate::nbt::Compound::new();
                c.set("id", crate::nbt::Tag::Str("Skull".into()));
                c.set("x", crate::nbt::Tag::Int(tx));
                c.set("y", crate::nbt::Tag::Int(ty));
                c.set("z", crate::nbt::Tag::Int(tz));
                c.set("SkullType", crate::nbt::Tag::Byte(item.damage as i8));
                // cq.d() 반대 → b() getHorizontalIndex (남0 서1 북2 동3, 위아래 −1)
                let rot = match rp::opposite(f) {
                    3 => 0,
                    4 => 1,
                    2 => 2,
                    5 => 3,
                    _ => -1,
                } * 4;
                c.set("Rot", crate::nbt::Tag::Byte(rot as i8));
                crate::tile::put_nbt(srv, tx, ty, tz, c);
                crate::mob::wither::check_wither_spawn(srv, tx, ty, tz);
                (one_less(item), 1000)
            } else {
                (Some(item.clone()), 1001)
            }
        }
        // zw.a(afi.aU) 호박: 앞 칸이 공기이고 aiv.e(adm, cj) — 눈 골렘(눈 블록 둘) 이나 철 골렘(T 자 철 + 귀퉁이 공기) 받침이면
        // 기본 상태 호박을 flag 3 으로 (onBlockAdded 가 골렘을 세운다). 아니면 1001
        86 => {
            if srv.world.get(tx, ty, tz) >> 4 == 0 && golem_base(srv, tx, ty, tz) {
                tick::set_block(srv, tx, ty, tz, 86 << 4);
                (one_less(item), 1000)
            } else {
                (Some(item.clone()), 1001)
            }
        }
        // yj 갑옷: 앞 칸의 생물에게 입히기 (못 입히면 떨굼)
        298..=317 => {
            if equip_armor(srv, tx, ty, tz, item) {
                (one_less(item), 1000)
            } else {
                default(srv)
            }
        }
        // aad 수레: 가운데 + 앞면 × 1.125 (y 는 floor(가운데 y) + 앞 y). 앞 칸이 레일이면 비탈 0.6 / 평평 0.1,
        // 아니면 앞 칸 재질이 공기이고 그 아래가 레일일 때 (아래 면이 아니고 아래 레일이 비탈이면 −0.4, 아니면 −0.9), 그 밖엔 떨굼
        id if crate::minecart::is_cart_item(id) => {
            let (cx, cy, cz) = (x as f64 + 0.5 + dx as f64 * 1.125, (y as f64 + 0.5).floor() + dy as f64, z as f64 + 0.5 + dz as f64 * 1.125);
            let here = srv.world.get(tx, ty, tz);
            let off = if crate::minecart::is_rail_id(here >> 4) {
                if crate::minecart::rail_ascending(here) { 0.6 } else { 0.1 }
            } else {
                let below = srv.world.get(tx, ty - 1, tz);
                if crate::randtick::mat(here) != b'a' || !crate::minecart::is_rail_id(below >> 4) {
                    return default(srv);
                }
                if f != 0 && crate::minecart::rail_ascending(below) { -0.4 } else { -0.9 }
            };
            crate::minecart::spawn_item_cart(srv, item, cx, cy + off, cz);
            (one_less(item), 1000)
        }
        _ => default(srv),
    }
}

/// zx.s() hasDisplayName → q() getDisplayName
fn display_name(it: &Item) -> Option<String> {
    it.tag.as_ref()?.compound("display")?.get("Name")?.str().map(|s| s.to_string())
}

/// ajm.b(adm, cj, zx) canDispenserPlace: 위더 해골 · y ≥ 2 · 평화로움 아님 · ajm.l() 받침 무늬가 이 칸을 품는다.
/// 무늬 맞추기(amd.a)는 정품이 24 방향 모두 보지만 여기선 세운 방향만 (mob/wither.rs check_wither_spawn 과 같은 범위 — 미확인 차이)
fn wither_base(srv: &Server, item: &Item, x: i32, y: i32, z: i32) -> bool {
    if item.damage != 1 || y < 2 || srv.level.difficulty() == 0 {
        return false;
    }
    let g = |x: i32, y: i32, z: i32| srv.world.get(x, y, z) >> 4;
    for (dx, dz) in [(1, 0), (0, 1)] {
        for col in 0..3 {
            let (ox, oz) = (x - dx * col, z - dz * col);
            let mid = (0..3).all(|k| g(ox + dx * k, y - 1, oz + dz * k) == 88);
            let bottom = g(ox + dx, y - 2, oz + dz) == 88 && g(ox, y - 2, oz) == 0 && g(ox + 2 * dx, y - 2, oz + 2 * dz) == 0;
            if mid && bottom {
                return true;
            }
        }
    }
    false
}

/// aiv.e(adm, cj): l() 눈 골렘 받침(" ","#","#" 눈 블록) || T() 철 골렘 받침("~ ~","###","~#~" 철 블록, ~ 공기) — 세운 방향만 (미확인 차이 같음)
fn golem_base(srv: &Server, x: i32, y: i32, z: i32) -> bool {
    let g = |x: i32, y: i32, z: i32| srv.world.get(x, y, z) >> 4;
    if g(x, y - 1, z) == 80 && g(x, y - 2, z) == 80 {
        return true;
    }
    if g(x, y - 1, z) != 42 || g(x, y - 2, z) != 42 {
        return false;
    }
    [(1, 0), (0, 1)].iter().any(|&(ax, az)| {
        g(x + ax, y - 1, z + az) == 42 && g(x - ax, y - 1, z - az) == 42 && g(x + ax, y, z + az) == 0 && g(x - ax, y, z - az) == 0 && g(x + ax, y - 2, z + az) == 0 && g(x - ax, y - 2, z - az) == 0
    })
}

/// alc.a(zx) addItem: 빈 칸 첫 자리에 (발사기 9칸)
fn add_to(p: Pos, it: Item) -> bool {
    let Some(kind) = tiles::kind(p) else { return false };
    for k in 0..kind.size() {
        if tiles::get(p, k).is_none() {
            tiles::set(p, k, Some(it));
            return true;
        }
    }
    false
}

fn equip_armor(srv: &mut Server, x: i32, y: i32, z: i32, item: &Item) -> bool {
    // ps.c(zx) armorType: 0 머리 1 몸 2 다리 3 발
    let slot = match item.id {
        298 | 302 | 306 | 310 | 314 => 0,
        299 | 303 | 307 | 311 | 315 => 1,
        300 | 304 | 308 | 312 | 316 => 2,
        301 | 305 | 309 | 313 | 317 => 3,
        _ => return false,
    };
    let (x0, y0, z0) = (x as f64, y as f64, z as f64);
    if let Some(i) = srv.players.iter().position(|p| !p.dead && p.x + 0.3 > x0 && p.x - 0.3 < x0 + 1.0 && p.y + 1.8 > y0 && p.y < y0 + 1.0 && p.z + 0.3 > z0 && p.z - 0.3 < z0 + 1.0) {
        let mut it = item.clone();
        it.count = 1;
        let old = srv.players[i].inv.armor[slot].take();
        srv.players[i].inv.armor[slot] = Some(it);
        srv.send_slot(i, 5 + slot as i16);
        if let Some(o) = old {
            crate::entity::drop_from_player(srv, i, o, false);
        }
        return true;
    }
    // po: 갑옷 거치대는 그 칸이 비었을 때 입힘 (pr 목록 순서는 미확인 — 플레이어 다음)
    if crate::armorstand::dispense_armor(srv, x, y, z, item) {
        return true;
    }
    if let Some(mi) = srv.mobs.list.iter().position(|m| {
        !m.removed && m.b.bb.max.x > x0 && m.b.bb.min.x < x0 + 1.0 && m.b.bb.max.y > y0 && m.b.bb.min.y < y0 + 1.0 && m.b.bb.max.z > z0 && m.b.bb.min.z < z0 + 1.0
    }) {
        let mut it = item.clone();
        it.count = 1;
        // 몹 장비 칸: 0 손, 1 발, 2 다리, 3 몸, 4 머리
        let k = 4 - slot;
        let m = &mut srv.mobs.list[mi];
        let old = std::mem::replace(&mut m.equipment[k], Some(it));
        m.meta_dirty = true;
        if let Some(o) = old {
            let (px, py, pz) = (m.b.pos.x, m.b.pos.y + 1.0, m.b.pos.z);
            crate::entity::spawn_item(srv, px, py, pz, o, true);
        }
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use crate::conn::Msg;
    use crate::proto::Item;

    /// 받은 S28 (사건, 자료)
    fn events(rx: &std::sync::mpsc::Receiver<Msg>) -> Vec<(i32, i32)> {
        let mut v = Vec::new();
        while let Ok(m) = rx.try_recv() {
            if let Msg::Packet(b) = m {
                if b.first() == Some(&0x28) {
                    let ev = i32::from_be_bytes([b[1], b[2], b[3], b[4]]);
                    let data = i32::from_be_bytes([b[13], b[14], b[15], b[16]]);
                    v.push((ev, data));
                }
            }
        }
        v
    }

    /// 동쪽(meta 5)을 보는 발사기 하나에 `it` 을 넣고 한 번 쏜다
    fn shoot(tag: &str, it: Item, front: u16) -> (crate::server::Server, Vec<(i32, i32)>) {
        let mut srv = crate::server::test_server(tag, 2);
        let (conn, rx) = crate::conn::Conn::test();
        let mut p = crate::player::Player::new(500, "t".into(), 500, conn);
        p.joined = true;
        p.x = -3.5;
        p.y = 4.0;
        p.z = 0.5;
        srv.players.push(p);
        crate::tick::set_block(&mut srv, 0, 4, 0, (super::DISPENSER << 4) | 5);
        crate::tick::set_block(&mut srv, 1, 4, 0, front);
        crate::container::tiles::ensure(&srv, (0, 4, 0));
        crate::container::tiles::set((0, 4, 0), 0, Some(it));
        while rx.try_recv().is_ok() {}
        super::fire(&mut srv, 0, 4, 0, false);
        let ev = events(&rx);
        (srv, ev)
    }

    fn items(srv: &crate::server::Server) -> Vec<(i16, i16)> {
        srv.entities.iter().filter_map(|e| match &e.kind {
            crate::entity::Kind::Item { item, .. } => Some((item.id, item.damage)),
            _ => None,
        }).collect()
    }

    /// kb zy.bz: aai.f(meta) 투척 물약만 xc 로 쏘고 (1002), 마시는 물약은 cn 기본 동작으로 아이템째 떨군다 (1000)
    #[test]
    fn potion_splash_thrown_drinkable_dropped() {
        let (srv, ev) = shoot("disp-splash", Item::new(373, 1, 16421), 0);
        eprintln!("[수치] 투척 물약: 물약 엔티티 {} 아이템 {:?} 사건 {ev:?}", srv.dims.here.potions.len(), items(&srv));
        assert_eq!(srv.dims.here.potions.len(), 1);
        assert!(items(&srv).is_empty());
        assert_eq!(ev, vec![(1002, 0), (2000, 2 + 3)], "1002 + 연기(동쪽: x+1 → 2, z 0 → +3)");
        let (srv, ev) = shoot("disp-drink", Item::new(373, 1, 8193), 0);
        eprintln!("[수치] 마시는 물약: 물약 엔티티 {} 아이템 {:?} 사건 {ev:?}", srv.dims.here.potions.len(), items(&srv));
        assert_eq!(srv.dims.here.potions.len(), 0);
        assert_eq!(items(&srv), vec![(373, 8193)]);
        assert_eq!(ev[0].0, 1000);
    }

    /// 눈덩이·달걀·경험치 병은 던지는 것(ka), 화염구는 1009
    #[test]
    fn throwables_and_fire_charge() {
        let before = crate::bow::snowball::count();
        let (srv, ev) = shoot("disp-snow", Item::new(332, 4, 0), 0);
        assert_eq!(crate::bow::snowball::count(), before + 1);
        assert!(items(&srv).is_empty());
        assert_eq!(ev[0].0, 1002);
        assert_eq!(crate::container::tiles::get((0, 4, 0), 0).map(|i| i.count), Some(3));
        let (srv, ev) = shoot("disp-charge", Item::new(385, 1, 0), 0);
        assert_eq!(srv.dims.here.fireballs.len(), 1);
        assert_eq!(ev[0].0, 1009);
    }

    /// zy.d 부싯돌: 앞이 돌이면 실패 1001 (내구도 그대로), 공기면 불 + 1000. 정품은 아래 블록을 보지 않는다
    #[test]
    fn flint_rules() {
        let (srv, ev) = shoot("disp-flint-stone", Item::new(259, 1, 0), 1 << 4);
        assert_eq!(ev[0].0, 1001);
        assert_eq!(crate::container::tiles::get((0, 4, 0), 0).map(|i| i.damage), Some(0));
        drop(srv);
        let (srv, ev) = shoot("disp-flint-air", Item::new(259, 1, 0), 0);
        assert_eq!(ev[0].0, 1000);
        assert_eq!(srv.world.get(1, 4, 0) >> 4, 51, "앞 칸이 공기면 불 (afi.ab) — 아래 블록 단단함은 안 봄");
    }
}
