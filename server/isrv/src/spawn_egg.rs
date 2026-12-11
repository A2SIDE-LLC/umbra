//! 스폰 에그 (정품 aax ItemMonsterPlacer). 아이템 383, 손상값 = pm(EntityList) 번호.
//! - 몹 스포너(블록 52)에 쓰면 스포너의 `EntityId` 를 바꾸고 S35 로 알린다.
//! - 다른 블록에 쓰면 누른 면 너머 칸 가운데에 몹을 만든다. 윗면 + 울타리면 y+0.5.
//! - 이름표로 이름이 붙은 에그(display.Name)면 CustomName.
//! - 크리에이티브가 아니면 1개 줄인다.
//! - 우리 서버에 없는 몹 번호는 조용히 아무 일도 하지 않는다 (정품도 spawnCreature 가 null).

use crate::mob::Kind;
use crate::proto::Item;
use crate::server::Server;

fn egg_kind(damage: i16) -> Option<Kind> {
    // ---- isrv12b ---- 1.12.2 서버: vi 번호 (갈라진 종류 5·6·23·27·28·29·31·32·4 는 1.8.9 바탕 몹 — egg_retype 가 종류 칸을)
    if crate::v1122::item::on() {
        let (old, _) = crate::v1122::names::entity(crate::v1122::names::num_name(damage as i32)?)?;
        return Kind::from_save_id(old);
    }
    crate::mob::kinds::ALL.iter().copied().find(|k| k.net_id() as i16 == damage)
}

/// ---- isrv12b ---- 1.12 갈라진 종류 알이면 막 만든 몹에 종류 칸 (mob::retype_1122)
fn egg_retype(srv: &mut Server, eid: i32, damage: i16) {
    if !crate::v1122::item::on() {
        return;
    }
    if let Some((_, Some((k, v)))) = crate::v1122::names::num_name(damage as i32).and_then(crate::v1122::names::entity) {
        crate::mob::retype_1122(srv, eid, k, &v);
    }
}

// ---- ctab ---- 손상값 → 모드 몹 (알이 있는 정의만: `egg: false` 는 정품 pm.a 에 없는 몹처럼 null)
pub fn v5_egg(damage: i16) -> Option<(u16, std::sync::Arc<crate::v5::ent::EntDef>)> {
    let n = u16::try_from(damage).ok().filter(|n| (crate::v5::ENT_MIN..=crate::v5::ENT_MAX).contains(n))?;
    crate::v5::ent::def(n).filter(|d| d.egg.is_some()).map(|d| (n, d))
}

/// aax: 이름 붙은 알이면 setCustomNameTag
pub fn name_mob(srv: &mut Server, eid: i32, held: &Item) {
    if let Some(name) = display_name(held) {
        if let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == eid) {
            m.custom_name = name;
            m.meta_dirty = true;
        }
    }
}

fn display_name(it: &Item) -> Option<String> {
    let t = it.tag.as_ref()?;
    let name = t.compound("display")?.get("Name")?;
    name.str().map(|s| s.to_string())
}

fn consume(srv: &mut Server, i: usize) {
    if srv.players[i].creative() {
        return;
    }
    let p = &mut srv.players[i];
    let h = p.inv.held;
    if let Some(it) = &mut p.inv.main[h] {
        it.count -= 1;
        if it.count <= 0 {
            p.inv.main[h] = None;
        }
    }
    srv.send_slot(i, 36 + h as i16);
}

/// 블록에 스폰 에그를 썼으면 true
/// ---- bug1165 ---- 1.16.5 모드의 1.13~1.16 새 몹 알 (확장 아이템 `<몹>_spawn_egg`). 정품 1.16.5 bou SpawnEggItem 은 알마다 EntityType 하나
/// (bou.a(EntityType) — bmd Items 등록 `bee_spawn_egg` ↔ aqe.g BEE). 1.12 때부터 있던 알은 여전히 spawn_egg(383)+번호
pub fn ext_egg(id: i16) -> Option<Kind> {
    if !crate::flat::on() {
        return None;
    }
    let x = crate::flat::item(id as i32)?;
    let mob = x.name.strip_prefix("minecraft:")?.strip_suffix("_spawn_egg")?;
    crate::mob::m16::by_name(mob).map(Kind::M16)
}

pub fn use_on_block(srv: &mut Server, i: usize, held: &Item, x: i32, y: i32, z: i32, face: u8) -> bool {
    let ext = ext_egg(held.id);
    if held.id != 383 && ext.is_none() {
        return false;
    }
    // ---- isrv12b ---- 1.12 꼴 (/give 로 받은 EntityTag 알) 도 손상값으로
    let norm;
    let held = if held.id == 383 && crate::v1122::item::on() && held.damage == 0 {
        norm = crate::v1122::item::to_189(held);
        &norm
    } else {
        held
    };
    let clicked = srv.world.get(x, y, z) >> 4;
    // ---- ctab ---- 모드 몹 알 (손상값 = 이 세계 v5 엔티티 번호 32000..32767, v5/ctab.rs)
    if let Some((num, def)) = v5_egg(held.damage).filter(|_| ext.is_none()) {
        // 정품은 스포너에 pm.b(번호) 이름을 적는다 — 모드 몹은 정품 스포너가 못 만드니 아무것도 안 함 (알도 그대로)
        if clicked == 52 {
            return true;
        }
        let (dx, dy, dz) = crate::place::face_offset(face);
        let (px, py, pz) = (x + dx, y + dy, z + dz);
        let yoff = if face == 1 && matches!(clicked, 85 | 113) { 0.5 } else { 0.0 };
        let eid = crate::v5::ent::spawn(srv, num, def, px as f64 + 0.5, py as f64 + yoff, pz as f64 + 0.5);
        name_mob(srv, eid, held);
        consume(srv, i);
        return true;
    }
    // 몹 스포너: 종류 바꾸기
    if clicked == 52 {
        let Some(kind) = ext.or_else(|| egg_kind(held.damage)) else { return true };
        if let Some(mut c) = crate::tile::get_nbt(srv, x, y, z) {
            if c.str("id") == "MobSpawner" {
                c.set("EntityId", crate::nbt::Tag::Str(kind.name().into()));
                crate::tile::put_nbt(srv, x, y, z, c);
                crate::tile::send_update(srv, x, y, z);
                consume(srv, i);
            }
        }
        return true;
    }
    let (dx, dy, dz) = crate::place::face_offset(face);
    let (px, py, pz) = (x + dx, y + dy, z + dz);
    let yoff = if face == 1 && matches!(clicked, 85 | 113) { 0.5 } else { 0.0 };
    // aax.a(adm, int, ..): pm.a(entityEggs) 에 없는 번호는 null — 거인 53·엔더 드래곤 63·위더 64·눈 골렘 97·철 골렘 99 는 알 색이 없다
    let Some(kind) = ext.or_else(|| egg_kind(held.damage).filter(|k| !matches!(k.net_id(), 53 | 63 | 64 | 97 | 99))) else { return true };
    let eid = crate::mob::summon(srv, kind, px as f64 + 0.5, py as f64 + yoff, pz as f64 + 0.5);
    if ext.is_none() {
        egg_retype(srv, eid, held.damage);
    }
    if let Some(name) = display_name(held) {
        if let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == eid) {
            m.custom_name = name;
            m.meta_dirty = true;
        }
    }
    consume(srv, i);
    true
}

/// ---- bug1165 ---- 1.16.5: 새 몹 알(확장 아이템)도 블록에 우클릭하면 그 몹 (shino 제보: 1.16.5 에서 몹이 대부분 소환 안 됨 — 1.13+ 알 전부였다)
#[cfg(test)]
mod tests16 {
    use super::*;
    use crate::ver::{set_current, SrvVer};

    #[test]
    fn 새_몹_알_16() {
        set_current(SrvVer::V1_16_5);
        let mut s = crate::server::test_server("egg16", 2);
        s.props.ver = SrvVer::V1_16_5;
        let (conn, rx) = crate::conn::Conn::test();
        std::mem::forget(rx);
        let mut p = crate::player::Player::new(1, "p1".into(), 1, conn);
        p.joined = true;
        p.y = 5.0;
        s.players.push(p);
        let gy = (0..80).rev().find(|&y| s.world.get(0, y, 2) >> 4 != 0).unwrap();
        // 정품 1.16.5 *_spawn_egg 중 1.12 에 없던 것 전부 — ext_egg 가 몹을 찾고, 쓰면 그 몹이 선다
        let mut n = 0;
        for name in crate::flat::table().items.iter().map(|x| x.name.clone()).filter(|n| n.ends_with("_spawn_egg")).collect::<Vec<_>>() {
            let x = crate::flat::item_named(&name).unwrap();
            let kind = ext_egg(x.id as i16).unwrap_or_else(|| panic!("{name}: 몹 없음"));
            let before = s.mobs.list.len();
            let held = Item::new(x.id as i16, 1, 0);
            s.players[0].inv.main[0] = Some(held.clone());
            assert!(crate::items::use_on_block(&mut s, 0, &held, 0, gy, 2, 1), "{name}");
            assert_eq!(s.mobs.list.len(), before + 1, "{name}: 몹이 안 섬");
            assert_eq!(s.mobs.list.last().unwrap().kind, kind, "{name}");
            n += 1;
        }
        assert!(n >= 20, "새 알 {n}개");
        set_current(SrvVer::V1_8_9);
    }
}
