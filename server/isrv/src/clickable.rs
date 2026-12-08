//! 누르면(우클릭·왼클릭) 일이 생기는 작은 블록들:
//! - 케이크 92 (afp.b): 먹을 수 있으면(wn.j(false): 배고프고 크리에이티브 아님) stat.cakeSlicesEaten, 허기 2·포화 0.1,
//!   한 입(메타 +1, flag 3), 6 이면 공기 — 우클릭(afp.a 활성)·왼클릭(afp.a(adm,cj,wn)) 둘 다
//! - 레드스톤 광석 73/74 (aja.e): 입자(세계 난수 18 번) 후 꺼진 것이면 켠다 — 우클릭은 super(거짓)라 놓기도 이어짐, 왼클릭·밟기도
//! - 드래곤 알 122 (agj.f): 1000 번까지 ±15/±7/±15 의 공기 칸을 찾아 옮김(flag 2) 후 원래 자리 공기 — 우클릭·왼클릭
//! - 가마솥 118 (afr.a): 물 양동이 → 3, 유리병 → 물병, 가죽 갑옷 색 지우기, 깃발 무늬 하나 지우기 (각 stat), 비교기 = 물 높이
//! - 화분 140 (agx.a, 타일 alg FlowerPot): 꽃·버섯·묘목·선인장·마른 덤불·고사리만, stat.flowerPotted, S35 동작 5.
//!   부서질 때 내용물 떨굼(afh.a — doTileDrops), 크리에이티브가 부수면 먼저 비움(agx.a(adm,cj,alz,wn))
//! - 주크박스 84 (ahq, 타일 RecordPlayer · RecordItem): 음반 aak.a 로 넣기(S28 1005 = 아이템 번호, stat.recordPlayed),
//!   우클릭·부서짐 ahq.e 로 빼기(S28 1005 데이터 0, uz 직접 — doTileDrops 와 무관, 줍기 지연 10)

use crate::nbt::{Compound, Tag};
use crate::proto::{Item, Out};
use crate::server::Server;
use crate::tick;

/// afp.b(adm, cj, alz, wn)
pub fn cake(srv: &mut Server, i: usize, x: i32, y: i32, z: i32) {
    let p = &srv.players[i];
    // wn.j(false) canEat: foodStats.c() needFood(<20) && !bA.a disableDamage
    if p.food >= 20 || p.creative() || p.spectator() {
        return;
    }
    srv.add_stat(i, "stat.cakeSlicesEaten", 1);
    // zr.a(int, float) addStats: 허기 min(+2, 20), 포화 min(포화 + 2×0.1×2, 허기)
    {
        let p = &mut srv.players[i];
        p.food = (p.food + 2).min(20);
        p.saturation = (p.saturation + 2.0f32 * 0.1 * 2.0).min(p.food as f32);
    }
    srv.send_health(i);
    let state = srv.world.get(x, y, z);
    let bites = state & 15;
    if bites < 6 {
        tick::set_block(srv, x, y, z, (state & !15) | (bites + 1));
    } else {
        tick::set_block(srv, x, y, z, 0);
    }
}

/// aja.f 입자 — 서버에선 패킷이 없지만 세계 난수를 쓴다 (6 면 × nextFloat 3)
fn ore_particles(srv: &mut Server) {
    let r = srv.mobs.rng();
    for _ in 0..6 {
        r.next_float();
        r.next_float();
        r.next_float();
    }
}

/// aja.e: 입자 + 꺼진 광석(73) → 켜진 광석(74) (flag 3)
pub fn redstone_ore(srv: &mut Server, x: i32, y: i32, z: i32) {
    ore_particles(srv);
    if srv.world.get(x, y, z) >> 4 == 73 {
        tick::set_block(srv, x, y, z, 74 << 4);
    }
}

/// agj.f: 드래곤 알 순간이동
pub fn dragon_egg(srv: &mut Server, x: i32, y: i32, z: i32) {
    let state = srv.world.get(x, y, z);
    if state >> 4 != 122 {
        return;
    }
    for _ in 0..1000 {
        let r = srv.mobs.rng();
        let dx = r.next_int_n(16) - r.next_int_n(16);
        let dy = r.next_int_n(8) - r.next_int_n(8);
        let dz = r.next_int_n(16) - r.next_int_n(16);
        let (tx, ty, tz) = (x + dx, y + dy, z + dz);
        if crate::randtick::mat(srv.world.get(tx, ty, tz)) == b'a' {
            if (0..256).contains(&ty) {
                tick::set_block_quiet(srv, tx, ty, tz, state);
            }
            tick::set_block(srv, x, y, z, 0);
            return;
        }
    }
}

// ───────── 가마솥 (afr) ─────────

fn take_one(srv: &mut Server, i: usize) {
    let h = srv.players[i].inv.held;
    if let Some(it) = &mut srv.players[i].inv.main[h] {
        it.count -= 1;
        if it.count <= 0 {
            srv.players[i].inv.main[h] = None;
        }
    }
}

/// wm.a(zx) 로 넣고, 남으면 칸 위 (x+0.5, y+1.5, z+0.5) 에 new uz (줍기 지연 0). 넣었으면 lf.a(xi) 창 다시 보냄
fn give_or_drop(srv: &mut Server, i: usize, it: Item, x: i32, y: i32, z: i32) {
    match srv.players[i].inv.add(it) {
        None => srv.send_inventory(i),
        Some(left) => crate::entity::spawn_item_delay(srv, x as f64 + 0.5, y as f64 + 1.5, z as f64 + 0.5, left, 0),
    }
}

/// afr.a(adm, cj, alz, int): flag 2 로 물 높이 + 비교기 갱신
pub fn set_cauldron(srv: &mut Server, x: i32, y: i32, z: i32, level: i32) {
    let s = srv.world.get(x, y, z);
    tick::set_block_quiet(srv, x, y, z, (s & !3) | level.clamp(0, 3) as u16);
    crate::redstone_diode::notify_comparators(srv, (x, y, z));
}

/// afr.a(…, wn, …) onBlockActivated. 손이 비었으면 true, 해당 없는 아이템이면 false (놓기 이어짐)
pub fn cauldron(srv: &mut Server, i: usize, x: i32, y: i32, z: i32) -> bool {
    let Some(held) = srv.players[i].inv.held_item().cloned() else { return true };
    let level = (srv.world.get(x, y, z) & 3) as i32;
    let creative = srv.players[i].creative();
    let hs = srv.players[i].inv.held;
    match held.id {
        // zy.ax 물 양동이
        326 => {
            if level < 3 {
                if !creative {
                    srv.players[i].inv.main[hs] = Some(Item::new(325, 1, 0));
                    srv.send_slot(i, 36 + hs as i16);
                }
                srv.add_stat(i, "stat.cauldronFilled", 1);
                set_cauldron(srv, x, y, z, 3);
            }
            true
        }
        // zy.bA 유리병 → zy.bz 물병 (크리에이티브도 물은 준다)
        374 => {
            if level > 0 {
                if !creative {
                    give_or_drop(srv, i, Item::new(373, 1, 0), x, y, z);
                    srv.add_stat(i, "stat.cauldronUsed", 1);
                    take_one(srv, i);
                    srv.send_slot(i, 36 + hs as i16);
                }
                set_cauldron(srv, x, y, z, level - 1);
            }
            true
        }
        // yj 가죽 갑옷 (yj.a.a) 이고 색이 있으면 (d_) 색 지우기 (c)
        298..=301 if level > 0 && held.tag.as_ref().and_then(|t| t.compound("display")).is_some_and(|d| matches!(d.get("color"), Some(Tag::Int(_)))) => {
            if let Some(it) = &mut srv.players[i].inv.main[hs] {
                if let Some(d) = it.tag.as_mut().and_then(|t| t.compound_mut("display")) {
                    d.remove("color");
                }
            }
            srv.send_slot(i, 36 + hs as i16);
            set_cauldron(srv, x, y, z, level - 1);
            srv.add_stat(i, "stat.armorCleaned", 1);
            true
        }
        // ym 깃발, aku.c(zx) > 0: 무늬 하나 지운 1개
        425 if level > 0 && banner_patterns(&held) > 0 => {
            let mut one = held.clone();
            one.count = 1;
            remove_last_pattern(&mut one);
            if held.count <= 1 && !creative {
                srv.players[i].inv.main[hs] = Some(one);
                srv.send_slot(i, 36 + hs as i16);
            } else {
                give_or_drop(srv, i, one, x, y, z);
                srv.add_stat(i, "stat.bannerCleaned", 1);
                if !creative {
                    take_one(srv, i);
                    srv.send_slot(i, 36 + hs as i16);
                }
            }
            if !creative {
                set_cauldron(srv, x, y, z, level - 1);
            }
            true
        }
        _ => false,
    }
}

/// aku.c(zx): BlockEntityTag.Patterns 개수
fn banner_patterns(it: &Item) -> usize {
    it.tag.as_ref().and_then(|t| t.compound("BlockEntityTag")).map(|b| b.list("Patterns").len()).unwrap_or(0)
}

/// aku.e(zx): 마지막 무늬를 빼고, 비면 BlockEntityTag·빈 태그를 지움
fn remove_last_pattern(it: &mut Item) {
    let Some(t) = it.tag.as_mut() else { return };
    let Some(b) = t.compound_mut("BlockEntityTag") else { return };
    let emptied = match b.get_mut("Patterns") {
        Some(Tag::List(_, v)) if !v.is_empty() => {
            v.pop();
            v.is_empty()
        }
        _ => return,
    };
    if emptied {
        t.remove("BlockEntityTag");
        if t.0.is_empty() {
            it.tag = None;
        }
    }
}

/// afr.a(adm, cj, alz, pk) onEntityCollidedWithBlock 의 조건: 타는 중이고 물이 있고 발이 물 높이 아래
pub fn cauldron_quench(level: i32, y: i32, min_y: f64) -> bool {
    level > 0 && min_y <= (y as f32 + (6.0 + 3.0 * level as f32) / 16.0) as f64
}

// ───────── 화분 (agx · alg) ─────────

/// agx.a(afh, int): 넣을 수 있는 것
fn pottable(block: i32, meta: i16) -> bool {
    matches!(block, 37 | 38 | 81 | 39 | 40 | 6 | 32) || (block == 31 && meta == 2)
}

fn pot_tile(x: i32, y: i32, z: i32, item: &str, data: i32) -> Compound {
    let mut c = Compound::new();
    c.set("id", Tag::Str("FlowerPot".into()));
    c.set("x", Tag::Int(x));
    c.set("y", Tag::Int(y));
    c.set("z", Tag::Int(z));
    c.set("Item", Tag::Str(item.into()));
    c.set("Data", Tag::Int(data));
    c
}

pub fn default_pot_tile(x: i32, y: i32, z: i32) -> Compound {
    pot_tile(x, y, z, "", 0)
}

/// alg.a(dn): Item 이 문자열이면 이름, 아니면 번호 → (아이템 번호, Data)
pub fn pot_contents(srv: &Server, x: i32, y: i32, z: i32) -> Option<(i16, i16)> {
    let c = crate::tile::get_nbt(srv, x, y, z)?;
    if c.str("id") != "FlowerPot" {
        return None;
    }
    let id = match c.get("Item") {
        Some(Tag::Str(s)) => crate::block::item_by_name(s).map(|r| r.id as i16)?,
        Some(t) => t.int().filter(|v| *v > 0)? as i16,
        None => return None,
    };
    Some((id, c.int("Data") as i16))
}

/// agx.a onBlockActivated
pub fn flower_pot(srv: &mut Server, i: usize, x: i32, y: i32, z: i32) -> bool {
    let Some(held) = srv.players[i].inv.held_item().cloned() else { return false };
    // yo ItemBlock 만 (블록 번호 아이템)
    if held.id >= 256 {
        return false;
    }
    let Some(row) = crate::block::item(held.id as i32) else { return false };
    if crate::tile::get_nbt(srv, x, y, z).is_some_and(|c| c.str("id") != "FlowerPot") {
        return false;
    }
    if pot_contents(srv, x, y, z).is_some() {
        return false;
    }
    if !pottable(held.id as i32, held.damage) {
        return false;
    }
    let name = format!("minecraft:{}", row.name);
    crate::tile::put_nbt(srv, x, y, z, pot_tile(x, y, z, &name, held.damage as i32));
    // adm.h(cj) markBlockForUpdate → alg.y_() S35
    crate::tile::send_update(srv, x, y, z);
    srv.add_stat(i, "stat.flowerPotted", 1);
    if !srv.players[i].creative() {
        take_one(srv, i);
        let hs = srv.players[i].inv.held;
        srv.send_slot(i, 36 + hs as i16);
    }
    true
}

// ───────── 주크박스 (ahq · aak) ─────────

/// 타일 RecordPlayer 의 음반 (RecordItem, 옛 Record 번호)
pub fn jukebox_record(srv: &Server, x: i32, y: i32, z: i32) -> Option<Item> {
    let c = crate::tile::get_nbt(srv, x, y, z)?;
    if let Some(r) = c.compound("RecordItem") {
        return Item::from_nbt(r);
    }
    let n = c.int("Record");
    (n > 0).then(|| Item::new(n as i16, 1, 0))
}

fn set_record(srv: &mut Server, x: i32, y: i32, z: i32, it: Option<Item>) {
    let mut c = crate::tile::get_nbt(srv, x, y, z).filter(|c| c.str("id") == "RecordPlayer").unwrap_or_else(|| {
        let mut c = Compound::new();
        c.set("id", Tag::Str("RecordPlayer".into()));
        c.set("x", Tag::Int(x));
        c.set("y", Tag::Int(y));
        c.set("z", Tag::Int(z));
        c
    });
    c.remove("Record");
    c.remove("RecordItem");
    if let Some(it) = it {
        c.set("RecordItem", Tag::Compound(it.to_nbt(None)));
    }
    crate::tile::put_nbt(srv, x, y, z, c);
    // akw.p_() markDirty → 비교기
    crate::redstone_diode::notify_comparators(srv, (x, y, z));
}

fn effect_1005(srv: &Server, x: i32, y: i32, z: i32, data: i32) {
    let mut o = Out::id(0x28);
    o.i32(1005).pos(x, y, z).i32(data).bool(false);
    srv.broadcast(o);
}

/// ahq.e(adm, cj, alz): 음반을 꺼내 칸 안 무작위 자리(0.7 폭)에 떨굼
fn eject(srv: &mut Server, x: i32, y: i32, z: i32) {
    let Some(rec) = jukebox_record(srv, x, y, z) else { return };
    effect_1005(srv, x, y, z, 0);
    set_record(srv, x, y, z, None);
    let r = srv.mobs.rng();
    let f = 0.7f32;
    let ox = (r.next_float() * f) as f64 + (1.0 - f) as f64 * 0.5;
    let oy = (r.next_float() * f) as f64 + (1.0 - f) as f64 * 0.2 + 0.6;
    let oz = (r.next_float() * f) as f64 + (1.0 - f) as f64 * 0.5;
    crate::entity::spawn_item_delay(srv, x as f64 + ox, y as f64 + oy, z as f64 + oz, rec, 10);
}

/// ahq.a onBlockActivated: has_record 면 빼고 true, 아니면 false (음반 aak.a 로 이어짐)
pub fn jukebox(srv: &mut Server, x: i32, y: i32, z: i32) -> bool {
    let s = srv.world.get(x, y, z);
    if s & 1 == 0 {
        return false;
    }
    eject(srv, x, y, z);
    tick::set_block_quiet(srv, x, y, z, s & !1);
    true
}

/// aak.a onItemUse (음반 2256..=2267)
pub fn record_on_block(srv: &mut Server, i: usize, held: &Item, x: i32, y: i32, z: i32) -> bool {
    if !(2256..=2267).contains(&held.id) {
        return false;
    }
    let s = srv.world.get(x, y, z);
    if s >> 4 != 84 || s & 1 != 0 {
        return false;
    }
    // ahq.a(adm, cj, alz, zx): 1개 복사 넣기 + has_record (flag 2)
    let mut one = held.clone();
    one.count = 1;
    set_record(srv, x, y, z, Some(Item::new(one.id, 1, one.damage)));
    tick::set_block_quiet(srv, x, y, z, s | 1);
    effect_1005(srv, x, y, z, held.id as i32);
    if !srv.players[i].creative() {
        take_one(srv, i);
        let hs = srv.players[i].inv.held;
        srv.send_slot(i, 36 + hs as i16);
    }
    srv.add_stat(i, "stat.recordPlayed", 1);
    true
}

/// 블록이 없어지기 직전 (afh.b breakBlock / agx.a onBlockHarvested): 주크박스 음반·화분 내용물
pub fn on_break(srv: &mut Server, x: i32, y: i32, z: i32, by: Option<usize>) {
    match srv.world.get(x, y, z) >> 4 {
        84 => eject(srv, x, y, z),
        140 => {
            if by.is_some_and(|i| srv.players[i].creative()) {
                return;
            }
            if let Some((id, d)) = pot_contents(srv, x, y, z) {
                if srv.level.rule_bool("doTileDrops") {
                    crate::entity::spawn_item(srv, x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.5, Item::new(id, 1, d), true);
                }
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// aez 모루: agr 처럼 2틱 예약 → uy (hurtEntities), 6 칸 떨어지면 i = ceil(6 − 1) = 5 → 피해 min(ceil(5 × 2), 40) = 10
    /// (ow.n anvil, 갑옷 적용), 땅에 닿으면 모루를 놓고 1022 (또는 금 단계 +1, 셋째면 사라짐)
    #[test]
    fn anvil_falls_and_hurts() {
        let mut s = crate::randtick::tests::overworld("anvil-fall");
        let mut m = crate::mob::Mob::new(crate::mob::Kind::Zombie, 1.5, 4.0, 1.5, 3);
        m.place(1.5, 4.0, 1.5, 0.0, 0.0);
        let eid = crate::mob::add(&mut s, m);
        crate::tick::set_block(&mut s, 1, 10, 1, (145 << 4) | 1);
        for _ in 0..2 {
            s.tick += 1;
            crate::tick::world_tick(&mut s);
        }
        // uy.t_ 첫 틱(Time 0)이 제 칸을 비운다 — 같은 틱의 엔티티 갱신
        crate::entity::tick_entities(&mut s);
        assert_eq!(s.world.get(1, 10, 1), 0, "2틱 뒤 떨어지기 시작");
        assert!(s.entities.iter().any(|e| matches!(e.kind, crate::entity::Kind::Falling { state, hurt: true, .. } if state == (145 << 4) | 1)));
        for _ in 0..60 {
            crate::entity::tick_entities(&mut s);
        }
        assert!(s.entities.iter().all(|e| !matches!(e.kind, crate::entity::Kind::Falling { .. })), "땅에 닿음");
        let z = s.mobs.list.iter().find(|m| m.eid == eid).unwrap();
        // 좀비 갑옷 2: 10 × 23 / 25 = 9.2
        assert!((z.health - (20.0 - 9.2)).abs() < 1e-4, "좀비 체력 {}", z.health);
        let here = s.world.get(1, 4, 1);
        // 방향 1 유지, 금 0 또는 1 (0.05 + 5 × 0.05 = 30% 로 한 단계)
        assert!(here == (145 << 4) | 1 || here == (145 << 4) | 1 | 4, "놓인 모루 {here:#x}");
    }

    /// agj.c/a → 10틱 예약 → agj.e: 아래가 공기면 ±32 청크가 실렸을 때 uy(기본 상태) — 안 실렸으면 바로 아래로,
    /// 그것도 정품대로 멈춘 칸 "자체"에 (밑 블록을 갈아 끼움)
    #[test]
    fn dragon_egg_falls() {
        let mut s = crate::randtick::tests::overworld("egg-fall");
        crate::tick::set_block(&mut s, 1, 10, 1, 122 << 4);
        for _ in 0..9 {
            s.tick += 1;
            crate::tick::world_tick(&mut s);
        }
        assert_eq!(s.world.get(1, 10, 1) >> 4, 122, "10틱 전에는 그대로");
        s.tick += 1;
        crate::tick::world_tick(&mut s);
        assert!(s.entities.iter().any(|e| matches!(e.kind, crate::entity::Kind::Falling { state, .. } if state == 122 << 4)), "떨어지는 알 엔티티");
        crate::entity::tick_entities(&mut s);
        assert_eq!(s.world.get(1, 10, 1), 0);
        // 실린 범위 끝 (청크 3, +32 칸은 안 실림): 바로 옮김 — 잔디(y 3) 자리에 알
        crate::tick::set_block(&mut s, 60, 10, 60, 122 << 4);
        for _ in 0..10 {
            s.tick += 1;
            crate::tick::world_tick(&mut s);
        }
        assert_eq!(s.world.get(60, 10, 60), 0);
        assert_eq!(s.world.get(60, 3, 60) >> 4, 122, "agj.e: 멈춘 칸 자체에 놓는다");
    }

    /// pk.d → aja.a(adm, cj, pk): 땅 위 몹이 밟은 floor(y − 0.2) 레드스톤 광석이 빛난다. 오징어(tx.s_ 거짓)는 아님
    #[test]
    fn mob_walking_lights_redstone_ore() {
        let mut s = crate::randtick::tests::overworld("ore-mob");
        std::mem::forget(crate::randtick::tests::add_player(&mut s, 4.5, 4.0, 4.5));
        s.mobs.no_natural = true;
        crate::tick::set_block_quiet(&mut s, 2, 3, 2, 73 << 4);
        crate::tick::set_block_quiet(&mut s, 6, 3, 6, 73 << 4);
        let mut cow = crate::mob::Mob::new(crate::mob::Kind::Cow, 2.5, 4.0, 2.5, 3);
        cow.b.on_ground = true;
        crate::mob::add(&mut s, cow);
        let sq = crate::mob::add(&mut s, crate::mob::Mob::new(crate::mob::Kind::Squid, 6.5, 4.0, 6.5, 3));
        for _ in 0..3 {
            s.tick += 1;
            crate::mob::tick(&mut s);
        }
        assert_eq!(s.world.get(2, 3, 2) >> 4, 74, "소가 밟음");
        assert!(s.mobs.list.iter().any(|m| m.eid == sq && m.b.on_ground), "오징어도 땅 위");
        assert_eq!(s.world.get(6, 3, 6) >> 4, 73, "오징어(tx.s_ 거짓)는 안 밟음");
    }

    #[test]
    fn cake_seven_bites_and_full_player_cannot_eat() {
        let mut s = crate::randtick::tests::overworld("cake");
        std::mem::forget(crate::randtick::tests::add_player(&mut s, 0.5, 4.0, 0.5));
        s.players[0].mode = 0;
        crate::tick::set_block_quiet(&mut s, 2, 4, 2, 92 << 4);
        s.players[0].food = 20;
        cake(&mut s, 0, 2, 4, 2);
        assert_eq!(s.world.get(2, 4, 2), 92 << 4, "배부르면 못 먹음");
        for k in 1..=6 {
            s.players[0].food = 10;
            cake(&mut s, 0, 2, 4, 2);
            assert_eq!(s.world.get(2, 4, 2), (92 << 4) | k);
            assert_eq!(s.players[0].food, 12);
        }
        s.players[0].food = 10;
        cake(&mut s, 0, 2, 4, 2);
        assert_eq!(s.world.get(2, 4, 2), 0, "일곱째 입에 사라짐");
        assert_eq!(crate::stats::get(&s.players[0].stats, "stat.cakeSlicesEaten"), 7);
    }

    #[test]
    fn redstone_ore_lights_and_egg_moves() {
        let mut s = crate::randtick::tests::overworld("ore-egg");
        crate::tick::set_block_quiet(&mut s, 2, 4, 2, 73 << 4);
        redstone_ore(&mut s, 2, 4, 2);
        assert_eq!(s.world.get(2, 4, 2), 74 << 4);
        crate::tick::set_block_quiet(&mut s, 5, 4, 5, 122 << 4);
        dragon_egg(&mut s, 5, 4, 5);
        assert_eq!(s.world.get(5, 4, 5), 0, "원래 자리는 비고");
        let moved = (-16..=16).flat_map(|dx| (-8..=8).flat_map(move |dy| (-16..=16).map(move |dz| (dx, dy, dz)))).filter(|&(dx, dy, dz)| s.world.get(5 + dx, 4 + dy, 5 + dz) >> 4 == 122).count();
        assert_eq!(moved, 1, "다른 자리에 하나");
    }

    #[test]
    fn cauldron_bucket_bottle_leather_banner_and_comparator() {
        let mut s = crate::randtick::tests::overworld("cauldron");
        std::mem::forget(crate::randtick::tests::add_player(&mut s, 0.5, 4.0, 0.5));
        s.players[0].mode = 0;
        s.players[0].inv.held = 0;
        crate::tick::set_block_quiet(&mut s, 2, 4, 2, 118 << 4);
        // 빈손 → true (아무 일 없음), 다른 아이템 → false
        assert!(cauldron(&mut s, 0, 2, 4, 2));
        s.players[0].inv.main[0] = Some(Item::new(1, 1, 0));
        assert!(!cauldron(&mut s, 0, 2, 4, 2));
        s.players[0].inv.main[0] = Some(Item::new(326, 1, 0));
        assert!(cauldron(&mut s, 0, 2, 4, 2));
        assert_eq!(s.world.get(2, 4, 2), (118 << 4) | 3);
        assert_eq!(s.players[0].inv.main[0].as_ref().map(|i| i.id), Some(325));
        assert_eq!(crate::redstone_diode::override_value(&s, 2, 4, 2), 3);
        // 병 2개 → 물병 하나 받고 병 하나 남음, 물 2
        s.players[0].inv.main[0] = Some(Item::new(374, 2, 0));
        cauldron(&mut s, 0, 2, 4, 2);
        assert_eq!(s.world.get(2, 4, 2) & 3, 2);
        assert_eq!(s.players[0].inv.main[0].as_ref().map(|i| i.count), Some(1));
        assert!(s.players[0].inv.main.iter().any(|x| x.as_ref().is_some_and(|i| i.id == 373 && i.damage == 0)));
        assert_eq!(crate::stats::get(&s.players[0].stats, "stat.cauldronUsed"), 1);
        // 색 있는 가죽 모자 → 색 지움, 물 1
        let mut cap = Item::new(298, 1, 0);
        let mut d = Compound::new();
        d.set("color", Tag::Int(0xFF0000));
        let mut t = Compound::new();
        t.set("display", Tag::Compound(d));
        cap.tag = Some(t);
        s.players[0].inv.main[0] = Some(cap);
        cauldron(&mut s, 0, 2, 4, 2);
        assert_eq!(s.world.get(2, 4, 2) & 3, 1);
        assert!(!s.players[0].inv.main[0].as_ref().unwrap().tag.as_ref().unwrap().compound("display").unwrap().has("color"));
        // 무늬 하나 깃발 → 무늬가 없어지고 태그도 지워짐, 물 0
        let mut ban = Item::new(425, 1, 1);
        let mut pat = Compound::new();
        pat.set("Pattern", Tag::Str("bo".into()));
        pat.set("Color", Tag::Int(0));
        let mut bet = Compound::new();
        bet.set("Patterns", Tag::List(10, vec![Tag::Compound(pat)]));
        let mut t = Compound::new();
        t.set("BlockEntityTag", Tag::Compound(bet));
        ban.tag = Some(t);
        s.players[0].inv.main[0] = Some(ban);
        cauldron(&mut s, 0, 2, 4, 2);
        assert_eq!(s.world.get(2, 4, 2) & 3, 0);
        let b = s.players[0].inv.main[0].as_ref().unwrap();
        assert!(b.id == 425 && b.tag.is_none(), "{b:?}");
        // 물이 없으면 병은 그대로
        s.players[0].inv.main[0] = Some(Item::new(374, 1, 0));
        cauldron(&mut s, 0, 2, 4, 2);
        assert_eq!(s.players[0].inv.main[0].as_ref().map(|i| i.id), Some(374));
        // 타는 엔티티 끄기 높이: 물 3 이면 y + 15/16 까지
        assert!(cauldron_quench(3, 4, 4.9) && !cauldron_quench(3, 4, 4.95) && !cauldron_quench(0, 4, 4.0));
    }

    #[test]
    fn flower_pot_accepts_only_plants_and_drops_contents() {
        let mut s = crate::randtick::tests::overworld("pot");
        std::mem::forget(crate::randtick::tests::add_player(&mut s, 0.5, 4.0, 0.5));
        s.players[0].mode = 0;
        s.players[0].inv.held = 0;
        crate::tick::set_block(&mut s, 2, 4, 2, 140 << 4);
        assert!(crate::tile::get_nbt(&s, 2, 4, 2).is_some_and(|c| c.str("id") == "FlowerPot"));
        s.players[0].inv.main[0] = Some(Item::new(1, 3, 0));
        assert!(!flower_pot(&mut s, 0, 2, 4, 2), "돌은 안 됨");
        s.players[0].inv.main[0] = Some(Item::new(31, 3, 1));
        assert!(!flower_pot(&mut s, 0, 2, 4, 2), "풀(1)은 안 되고 고사리(2)만");
        s.players[0].inv.main[0] = Some(Item::new(38, 3, 4));
        assert!(flower_pot(&mut s, 0, 2, 4, 2));
        assert_eq!(pot_contents(&s, 2, 4, 2), Some((38, 4)));
        assert_eq!(crate::tile::get_nbt(&s, 2, 4, 2).unwrap().str("Item"), "minecraft:red_flower");
        assert_eq!(s.players[0].inv.main[0].as_ref().map(|i| i.count), Some(2));
        assert!(!flower_pot(&mut s, 0, 2, 4, 2), "이미 찼음");
        // S35 동작 5, Item 은 번호
        let pk = crate::tile::tile_packet(&crate::tile::get_nbt(&s, 2, 4, 2).unwrap());
        assert_eq!(pk.0[9], 5);
        let before = s.entities.len();
        crate::tick::break_block(&mut s, 2, 4, 2, Some(0), true);
        let ids: Vec<(i16, i16)> = s.entities[before..].iter().filter_map(|e| if let crate::entity::Kind::Item { item, .. } = &e.kind { Some((item.id, item.damage)) } else { None }).collect();
        assert!(ids.contains(&(38, 4)) && ids.contains(&(390, 0)), "{ids:?}");
    }

    #[test]
    fn jukebox_insert_eject_comparator_and_break() {
        let mut s = crate::randtick::tests::overworld("juke");
        std::mem::forget(crate::randtick::tests::add_player(&mut s, 0.5, 4.0, 0.5));
        s.players[0].mode = 0;
        s.players[0].inv.held = 0;
        crate::tick::set_block(&mut s, 2, 4, 2, 84 << 4);
        assert!(!jukebox(&mut s, 2, 4, 2), "비었으면 거짓 (음반 쓰기로)");
        let rec = Item::new(2258, 1, 0);
        s.players[0].inv.main[0] = Some(rec.clone());
        assert!(record_on_block(&mut s, 0, &rec, 2, 4, 2));
        assert_eq!(s.world.get(2, 4, 2), (84 << 4) | 1);
        assert!(s.players[0].inv.main[0].is_none());
        assert_eq!(crate::redstone_diode::override_value(&s, 2, 4, 2), 3);
        assert_eq!(crate::stats::get(&s.players[0].stats, "stat.recordPlayed"), 1);
        // 이미 있으면 음반 못 넣음
        assert!(!record_on_block(&mut s, 0, &rec, 2, 4, 2));
        let before = s.entities.len();
        assert!(jukebox(&mut s, 2, 4, 2));
        assert_eq!(s.world.get(2, 4, 2), 84 << 4);
        assert_eq!(s.entities.len(), before + 1);
        assert_eq!(crate::redstone_diode::override_value(&s, 2, 4, 2), 0);
        // 넣고 부수면 음반도 떨어짐 (크리에이티브여도 — ahq.b)
        s.players[0].inv.main[0] = Some(rec.clone());
        record_on_block(&mut s, 0, &rec, 2, 4, 2);
        s.players[0].mode = 1;
        let before = s.entities.len();
        crate::tick::break_block(&mut s, 2, 4, 2, Some(0), true);
        assert_eq!(s.entities.len(), before + 1);
    }
}
