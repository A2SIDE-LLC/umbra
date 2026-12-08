//! 캐기·부수기 (lg ItemInWorldManager · lm.a(ir) C07 · afh.a harvestBlock)

use super::*;

pub(super) fn reach_ok(srv: &Server, i: usize, x: i32, y: i32, z: i32) -> bool {
    let (ex, ey, ez) = srv.players[i].eye();
    let (dx, dy, dz) = (ex - (x as f64 + 0.5), ey - (y as f64 + 0.5) + 1.5, ez - (z as f64 + 0.5));
    // lm.a(ir): d = 플레이어 발 + 1.5 와 블록 가운데 거리 제곱 > 36 이면 무시
    let _ = dy;
    let fy = srv.players[i].y + 1.5 - (y as f64 + 0.5);
    dx * dx + fy * fy + dz * dz <= 36.0
}

/// ko.a(adm, cj, wn) isBlockProtected (통합 서버 MinecraftServer.a = 늘 거짓): 겉세계만, op 목록이 비었으면 아님,
/// op(lx.h)이면 아님, spawn-protection ≤ 0 이면 아님, 아니면 max(|x − 스폰 x|, |z − 스폰 z|) ≤ 보호
pub fn protected(srv: &Server, i: usize, x: i32, z: i32) -> bool {
    if !srv.props.dedicated || srv.world.dim != 0 || srv.perms.ops.is_empty() {
        return false;
    }
    let p = &srv.players[i];
    if srv.perms.op_of(p.uuid, &p.name, srv.online_mode()).is_some() || srv.lan().is_some_and(|(_, c)| c) {
        return false;
    }
    if srv.props.spawn_protection <= 0 {
        return false;
    }
    let (sx, _, sz) = srv.level.spawn();
    (x - sx).abs().max((z - sz).abs()) <= srv.props.spawn_protection
}

/// le.a(wn, cj) isBlockModifiable: 보호 아님 && 세계 경계 안
pub fn modifiable(srv: &Server, i: usize, x: i32, z: i32) -> bool {
    !protected(srv, i, x, z) && srv.border.contains_block(x, z)
}

pub fn dig(srv: &mut Server, i: usize, status: u8, x: i32, y: i32, z: i32, face: u8) {
    match status {
        // 3 묶음 버리기 / 4 하나 버리기 (lm: 핫바 손에 든 것)
        3 | 4 => {
            if srv.players[i].spectator() {
                return;
            }
            // ---- mods v6 서버 ---- ITEM_DROP PRE: 막으면 칸 그대로 S2F (정품 lm 이 거절한 클릭처럼 클라를 바로잡는다)
            if crate::v5::event::item_drop_pre(srv, i, status == 3) {
                return;
            }
            let p = &mut srv.players[i];
            let held = p.inv.held;
            let Some(mut it) = p.inv.main[held].take() else { return };
            let drop = if status == 3 {
                it.clone()
            } else {
                let mut one = it.clone();
                one.count = 1;
                it.count -= 1;
                if it.count > 0 {
                    p.inv.main[held] = Some(it);
                }
                one
            };
            entity::drop_thrown(srv, i, drop);
            // wn.dropOneItem 548: this.b(na.v) = stat.drop +1
            srv.add_stat(i, "stat.drop", 1);
            srv.send_slot(i, 36 + held as i16);
        }
        // 5 아이템 사용 끝 (활 쏘기·먹기 취소)
        5 => {
            crate::bow::release(srv, i);
            srv.players[i].using = None;
            srv.players[i].v12.using_off = false
        }
        0 | 1 | 2 => {
            // lm.a(ir) 337-: 거리² > 36 이면 무시, 높이 >= 건축 한계(MinecraftServer.an — max-build-height) 이면 무시
            if !reach_ok(srv, i, x, y, z) || y >= srv.props.build_limit {
                return;
            }
            // lm.a(ir) 369: 파기 시작은 !보호 && 경계 안 (le.a(wn, cj) 와 같은 두 조건)일 때만, 아니면 S23 로 되돌림
            if status == 0 && !modifiable(srv, i, x, z) {
                srv.send_block(i, x, y, z);
                return;
            }
            match status {
                0 => {
                    // lg.a(cj,cq) 92-104: 관전자는 아무것도, 모험(allowEdit 거짓)은 든 것의 CanDestroy 가 그 블록이어야
                    if !srv.players[i].creative() && crate::dig::adventure_blocked(srv, i, srv.world.get(x, y, z) >> 4) {
                        return;
                    }
                    // 검사: adm.a(wn,cj,cq) extinguishFire (adm.java:1550-1558) — lg.a 가 창작(85)·서바이벌(107) 모두 먼저 부른다.
                    // 누른 면 옆 칸이 불(51)이면 효과 1004 (lb: 64칸 안 모두, wn=null 이라 자신 포함) + 공기.
                    let (fx, fy, fz) = crate::place::face_offset(face);
                    let (ox, oy, oz) = (x + fx, y + fy, z + fz);
                    let put_out = srv.world.get(ox, oy, oz) >> 4 == 51;
                    if put_out {
                        let mut o = Out::id(0x28);
                        o.i32(1004).pos(ox, oy, oz).i32(0).bool(false);
                        let (cx, cy, cz) = (ox as f64, oy as f64, oz as f64);
                        for p in &srv.players {
                            if p.joined && (p.x - cx).powi(2) + (p.y - cy).powi(2) + (p.z - cz).powi(2) < 64.0 * 64.0 {
                                p.conn.send_raw(o.0.clone());
                            }
                        }
                        set_block(srv, ox, oy, oz, 0);
                    }
                    let state = srv.world.get(x, y, z);
                    let creative = srv.players[i].creative();
                    // 크리에이티브: lg.a 85 `if (!extinguish) b(pos)`. lg.b(163-165): 손에 칼(aay)이면 fv 없이 false,
                    // 아니면 부순 뒤 fv(187-188).
                    let sword = srv.players[i].inv.held_item().is_some_and(|it| matches!(it.id, 267 | 268 | 272 | 276 | 283));
                    if creative {
                        if !put_out && !sword {
                            // ---- mods v6 서버 ---- BLOCK_BREAK PRE (막으면 S23·S35 로 되돌림)
                            if !crate::v5::event::block_break_pre(srv, i, x, y, z) {
                                break_block(srv, x, y, z, Some(i), false);
                                crate::v5::event::block_break_post(srv, i, x, y, z, state);
                            }
                            srv.send_block(i, x, y, z);
                        }
                        return;
                    }
                    // lg.a(cj,cq) 107-125: onBlockClicked → 상대 단단함 ≥ 1 이면 바로 lg.b, 아니면 파기 시작·S25 (dig.rs)
                    crate::dig::start(srv, i, (x, y, z), |srv| match state >> 4 {
                        25 => crate::noteblock::clicked(srv, i, x, y, z),
                        92 => crate::clickable::cake(srv, i, x, y, z),
                        73 | 74 => crate::clickable::redstone_ore(srv, x, y, z),
                        122 => crate::clickable::dragon_egg(srv, x, y, z),
                        _ => {}
                    });
                }
                _ => {
                    if status == 1 {
                        // lg.e(): 취소
                        crate::dig::cancel(srv, i);
                    } else {
                        // lg.a(cj) blockRemoving: 걸린 틱 × 상대 단단함 ≥ 0.7 이면 부수고, 아니면 늦은 파기로 넘김 (dig.rs)
                        crate::dig::finish(srv, i, (x, y, z));
                    }
                    // lm 367-382: 취소·완료 뒤 그 칸이 공기가 아니면 fv(S23) 로 바로잡는다
                    if srv.world.get(x, y, z) >> 4 != 0 {
                        srv.send_block(i, x, y, z);
                    }
                }
            }
        }
        _ => {}
    }
}

/// 블록 하나 부수기 (lg.b(cj) tryHarvestBlock → afh.b(adm, cj, alz, float, int) dropBlockAsItem). 문·침대 짝도 같이
pub fn break_block(srv: &mut Server, x: i32, y: i32, z: i32, by: Option<usize>, drops: bool) {
    let state = srv.world.get(x, y, z);
    let id = state >> 4;
    if id == 0 {
        return;
    }
    // 피스톤 머리를 부수면 뒤의 확장된 피스톤도 떨어진다 (alt.b breakBlock)
    if id == 34 {
        crate::piston::head_broken(srv, x, y, z);
    }
    // 해골은 타일의 SkullType 이 아이템 손상값 (ajm.j / aat)
    let skull_type = if id == 144 { Some(crate::tile::get_nbt(srv, x, y, z).map(|c| c.int("SkullType") as i16).unwrap_or(0)) } else { None };
    // 2001 블록 부서짐 효과 (소리·조각) — 부순 사람 빼고 (그 사람 클라는 스스로 낸다)
    let mut fx = Out::id(0x28);
    // 데이터는 afh.f(상태) = 블록 id | 메타 << 12 (클라 bfr 2001 이 data & 4095 / data >> 12 로 푼다)
    fx.i32(2001).pos(x, y, z).i32(((state >> 4) as i32) | (((state & 15) as i32) << 12)).bool(false);
    match by {
        Some(i) => srv.broadcast_except(i, &fx),
        None => srv.broadcast(fx),
    }
    // afh.harvestBlock 623: na.ab[블록] +1 (통계 이름은 그 블록 아이템의 레지스트리 이름)
    if let Some(i) = by {
        if !srv.players[i].creative() {
            if let Some(it) = crate::block::ITEMS.iter().find(|r| r.block == id as i32) {
                srv.add_stat(i, &format!("stat.mineBlock.minecraft.{}", it.name), 1);
            }
        }
    }
    crate::clickable::on_break(srv, x, y, z, by);
    // ---- isrv12 ---- atr.b breakBlock: 셜커 상자는 내용을 흩뿌리지 않고 담은 아이템 하나로 (창작이어도 떨굼 — 비고 이름 없을 때만 안 떨굼)
    if crate::v1122::blocks::is_shulker(id) {
        let creative = by.is_some_and(|i| srv.players[i].creative());
        crate::container::tiles::ensure(srv, (x, y, z));
        if let Some(t) = crate::container::tiles::with(|t| t.map.remove(&(x, y, z))) {
            if let Some(it) = crate::v1122::blocks::shulker_item(id, &t.items, t.name.as_deref(), creative).filter(|_| srv.level.rule_bool("doTileDrops")) {
                entity::spawn_item(srv, x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.5, it, true);
            }
        }
    }
    crate::container::on_break(srv, x, y, z);
    crate::tile::remove(srv, x, y, z);
    // afh.a(adm, cj, alz, wn) onBlockHarvested (철사 + 가위 = 해제)
    if let Some(i) = by {
        let held = srv.players[i].inv.held_item().cloned();
        crate::redstone_sensor::wire_harvested(srv, x, y, z, held.as_ref());
        // ---- mods v5 3단계 ---- 같은 자리 (onBlockHarvested)
        if id >= crate::v5::block::BLOCK_FIRST {
            let eid = srv.players[i].eid;
            crate::v5::logic::fire(srv, crate::v5::block::hook::HARVESTED, x, y, z, state, eid, 0);
        }
    }
    set_block(srv, x, y, z, 0);
    // 짝 (문 위아래, 침대 머리/발, 큰 꽃 위아래)
    let other = match id {
        64 | 71 | 193..=197 => Some(if state & 8 != 0 { (0, -1, 0) } else { (0, 1, 0) }),
        175 => Some(if state & 8 != 0 { (0, -1, 0) } else { (0, 1, 0) }),
        26 => {
            let (dx, _, dz) = place::face_offset(match state & 3 {
                0 => 3,
                1 => 4,
                2 => 2,
                _ => 5,
            });
            Some(if state & 8 != 0 { (-dx, 0, -dz) } else { (dx, 0, dz) })
        }
        _ => None,
    };
    if let Some((dx, dy, dz)) = other {
        if srv.world.get(x + dx, y + dy, z + dz) >> 4 == id {
            srv.world.set(x + dx, y + dy, z + dz, 0);
            notify_around(srv, x + dx, y + dy, z + dz);
        }
    }
    let creative = by.is_some_and(|i| srv.players[i].creative());
    if let Some(i) = by {
        if !creative {
            // wn.a(afh) 부수기 허기 0.025
            // ---- s1122 ---- 1.12.2 aow.a(…harvestBlock) 0.005
            srv.players[i].exhaustion += if crate::v1122::combat::on(srv) { 0.005 } else { 0.025 };
            damage_held_tool(srv, i, id);
        }
    }
    if drops && !creative && srv.level.rule_bool("doTileDrops") {
        let held = by.and_then(|i| srv.players[i].inv.held_item().cloned());
        let r = srv.rand();
        for it in crate::drops::drops(state, held.as_ref(), r) {
            entity::spawn_item(srv, x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.5, it, true);
        }
        if let Some(d) = skull_type {
            entity::spawn_item(srv, x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.5, crate::proto::Item::new(397, 1, d), true);
        }
        crate::xp::on_block_broken(srv, x, y, z, state, held.as_ref());
        crate::mob::more::on_block_dropped(srv, x, y, z, state, held.as_ref());
    }
}

pub(super) fn damage_held_tool(srv: &mut Server, i: usize, block: u16) {
    let p = &mut srv.players[i];
    let held = p.inv.held;
    let Some(it) = &mut p.inv.main[held] else { return };
    // zw.a(zx, adm, afh, cj, pr) onBlockDestroyed (dig.rs tool_wear)
    let Some(n) = crate::dig::tool_wear(it.id, block) else { return };
    // zx.a(int, pr) damageItem → 내구성 (enchant::damage_item). 0 개가 되면 lg.b: wn.ca() 든 것 없앰
    if crate::enchant::with_rng(|r| crate::enchant::damage_item(it, n, false, r)) {
        p.inv.main[held] = None;
    }
    srv.send_slot(i, 36 + held as i16);
}
