//! 블록에 쓰기·놓기 (lm.a(ja) C08 · afh.a onBlockActivated · yc ItemBlock.a)

use super::*;
use crate::v1122::blocks as b12;

/// 손으로 누르면 반응하는 블록 (afh.a(adm, cj, alz, wn, cq, float, float, float) onBlockActivated)
pub(super) fn activate(srv: &mut Server, i: usize, x: i32, y: i32, z: i32) -> bool {
    let state = srv.world.get(x, y, z);
    let id = state >> 4;
    match id {
        // 침대 (afg.a): 잠자기 / 지옥·엔드 폭발 — sleep.rs
        26 => crate::sleep::activate(srv, i, x, y, z),
        // 표지판 (ajl.a onBlockActivated → aln.b(wn) executeCommand): clickEvent run_command — 표지판이면 늘 true
        63 | 68 => crate::tile::sign_click(srv, i, x, y, z),
        // 케이크 한 입 (afp.a → b) · 드래곤 알 순간이동 (agj.a → f) — clickable.rs
        92 => {
            crate::clickable::cake(srv, i, x, y, z);
            true
        }
        122 => {
            crate::clickable::dragon_egg(srv, x, y, z);
            true
        }
        // 울타리 (agt.a): zz.a 끈 묶은 몹을 매듭으로 — 옮긴 게 없으면 거짓(놓기 이어짐)
        85 | 113 | 188..=192 => crate::lead::attach_to_fence(srv, i, x, y, z),
        // 레드스톤 광석 (aja.a): 켜고 super.a(거짓) — 손에 든 블록 놓기는 이어진다
        73 | 74 => {
            crate::clickable::redstone_ore(srv, x, y, z);
            false
        }
        // 나무 문: 열고 닫기 (아래 반쪽 bit 4)
        64 | 193..=197 => {
            let (lx, ly, lz) = if state & 8 != 0 { (x, y - 1, z) } else { (x, y, z) };
            let lower = srv.world.get(lx, ly, lz);
            if lower >> 4 != id {
                return true;
            }
            set_block(srv, lx, ly, lz, lower ^ 4);
            let mut fx = Out::id(0x28);
            fx.i32(crate::v1122::wire::door_fx_id(id, lower & 4 == 0, crate::v1122::combat::on(srv)))
                .pos(lx, ly, lz)
                .i32(0)
                .bool(false);
            srv.broadcast_except(i, &fx);
            true
        }
        // 나무 다락문·울타리 문: bit 4 / 레버: bit 8
        96 | 107 | 183..=187 => {
            set_block(srv, x, y, z, state ^ 4);
            let mut fx = Out::id(0x28);
            fx.i32(crate::v1122::wire::door_fx_id(id, state & 4 == 0, crate::v1122::combat::on(srv)))
                .pos(x, y, z)
                .i32(0)
                .bool(false);
            srv.broadcast_except(i, &fx);
            true
        }
        69 => {
            set_block(srv, x, y, z, state ^ 8);
            crate::redstone::update_around(srv, x, y, z);
            true
        }
        // 반복기: 지연 1..4 바꾸기 (ajf.a)
        93 | 94 => {
            let delay = (state >> 2) & 3;
            let meta = (state & 3) | (((delay + 1) & 3) << 2);
            set_block(srv, x, y, z, ((state >> 4) << 4) | meta);
            // ---- rest165 ---- 1.16 bzi.a(RepeaterBlock.use): setBlock(DELAY 돌림) 뿐 — 소리 없음 (정품 1.16.5 클라 기록 J6 에도 없음).
            // 1.8·1.12 는 예전 그대로 둔다 (1.8 ajf.a 도 소리가 없어 보이나 이 레인 범위 밖 — 미확인)
            if !crate::flat::on() {
                let mut o = Out::id(0x29);
                o.string("random.click").i32((x * 8) as i32).i32((y * 8) as i32).i32((z * 8) as i32).f32(0.3).u8((0.5 * 63.0) as u8);
                srv.broadcast(o);
            }
            true
        }
        // 비교기: 비교/빼기 모드 (afx.a)
        149 | 150 => crate::redstone_diode::comparator_activate(srv, x, y, z),
        // 음 블록: 음 +1 (aii.a)
        25 => crate::noteblock::activate(srv, x, y, z),
        // ---- engfix ---- TNT (ake.a onBlockActivated): 부싯돌·화염구면 그 플레이어가 점화자. 아니면 거짓 → 놓기로
        46 => crate::tnt::activate(srv, i, x, y, z),
        77 | 143 => {
            if state & 8 == 0 {
                set_block(srv, x, y, z, state | 8);
                crate::redstone::update_around(srv, x, y, z);
                schedule(srv, x, y, z, id, if id == 77 { 20 } else { 30 });
            }
            true
        }
        // 창 여는 블록 (container::open_block), 나머지 누르는 블록은 놓기만 막는다
        54 | 146 | 58 | 61 | 62 | 116 | 117 | 130 | 138 | 145 | 154 | 23 | 158 => crate::container::open_block(srv, i, x, y, z) || true,
        // ---- isrv12 ---- 셜커 상자 (atr.a)
        b12::SHULKER_FIRST..=b12::SHULKER_LAST => crate::container::open_block(srv, i, x, y, z) || true,
        // ---- isflat ---- 1.16.5 모드 작업 블록 (용광로·훈연기·석재 절단기·대장장이 작업대 — flat::work)
        n if n >= crate::flat::EXT_FIRST && crate::flat::row(n).is_some() => crate::flat::work::activate(srv, i, x, y, z),
        // 커맨드 블록: 정품은 크리에이티브면 창을 연다 (우리는 타일 갱신만)
        137 | 210 | 211 => crate::commandblock::activate(srv, i, x, y, z),
        // ---- fix12s-struct ---- 1.12 구조물 블록 (aul.a)
        crate::v1122::structblock::BLOCK if crate::v1122::blocks::on() => crate::v1122::structblock::activate(srv, i, x, y, z),
        // 주크박스 (ahq.a) · 가마솥 (afr.a) · 화분 (agx.a) — clickable.rs. 거짓이면 아이템 쓰기·놓기로 이어진다
        84 => crate::clickable::jukebox(srv, x, y, z),
        118 => crate::clickable::cauldron(srv, i, x, y, z),
        140 => crate::clickable::flower_pot(srv, i, x, y, z),
        _ => false,
    }
}

pub fn place(srv: &mut Server, i: usize, x: i32, y: i32, z: i32, face: u8, cur: (f32, f32, f32)) {
    if srv.players[i].dead {
        return;
    }
    // 아이템만 쓰기 (pos -1, face 255): 먹기·양동이 퍼기
    if face == 255 {
        // ---- mods v6 서버 ---- ITEM_USE PRE (막으면 든 칸 S2F)
        if crate::v5::event::item_use_pre(srv, i) {
            return;
        }
        crate::items::use_item(srv, i);
        return;
    }
    if srv.players[i].spectator() {
        return;
    }
    let held_slot = srv.players[i].inv.held;
    let resend = |srv: &Server| {
        srv.send_block(i, x, y, z);
        let (dx, dy, dz) = place::face_offset(face);
        srv.send_block(i, x + dx, y + dy, z + dz);
        srv.send_slot(i, 36 + held_slot as i16);
    };
    // lm.a(ja) 408-416: y < 한계 − 1 이거나 (위 면이 아니고 y < 한계) 일 때만 쓰기, 아니면 build.tooHigh (빨강) + 되돌림
    let limit = srv.props.build_limit;
    if !(y < limit - 1 || (face != 1 && y < limit)) {
        let mut o = Out::id(0x02);
        o.string(&format!("{{\"translate\":\"build.tooHigh\",\"with\":[\"{limit}\"],\"color\":\"red\"}}")).u8(1); // ---- iscmd2 ---- S02(eu) 위치 1
        srv.players[i].conn.send(o);
        resend(srv);
        return;
    }
    // 409: this.r(움직임 확인) && 발 기준 블록 가운데 거리² < 64 && !보호 && 경계 안
    let (px, py, pz) = (srv.players[i].x, srv.players[i].y, srv.players[i].z);
    let d2 = (px - (x as f64 + 0.5)).powi(2) + (py - (y as f64 + 0.5)).powi(2) + (pz - (z as f64 + 0.5)).powi(2);
    if !srv.world.is_loaded(x >> 4, z >> 4) || !(d2 < 64.0) || !modifiable(srv, i, x, z) {
        resend(srv);
        return;
    }
    // ---- mods v6 서버 ---- INTERACT_BLOCK PRE: 막으면 바로 위 정품 거절과 같이 되돌림 (두 칸 S23 + 든 칸 S2F)
    if crate::v5::event::wants(srv, crate::v5::event::kind::INTERACT_BLOCK, crate::v5::event::PRE) {
        let eid = srv.players[i].eid;
        let ev = crate::v5::event::Event::pre(crate::v5::event::kind::INTERACT_BLOCK, vec![eid as f64, x as f64, y as f64, z as f64, face as f64, cur.0 as f64, cur.1 as f64, cur.2 as f64, held_slot as f64]);
        if crate::v5::event::pre(srv, ev).0 {
            resend(srv);
            return;
        }
    }
    if !srv.players[i].sneaking || srv.players[i].inv.held_item().is_none() {
        // ---- mods v5 3단계 ---- v5 블록 onBlockActivated (1 = 처리함 → 놓기 안 함)
        let s = srv.world.get(x, y, z);
        if crate::v5::logic::wants(s >> 4, crate::v5::block::hook::USE) {
            let eid = srv.players[i].eid;
            if crate::v5::logic::fire(srv, crate::v5::block::hook::USE, x, y, z, s, eid, face as i32) != 0 {
                resend(srv);
                return;
            }
        }
        // ---- mods v6 컨테이너 ---- use 훅이 0 이고 인벤토리가 있는 v5 블록 → 상자식 창 (정품 BlockFurnace.onBlockActivated)
        if crate::container::is_v5_container(s >> 4) {
            crate::container::open_v5(srv, i, (x, y, z));
            resend(srv);
            return;
        }
        if activate(srv, i, x, y, z) {
            resend(srv);
            return;
        }
    }
    let Some(held) = srv.players[i].inv.held_item().cloned() else {
        resend(srv);
        return;
    };
    // 모험(wn.bA.e allowEdit 거짓): 블록 아닌 아이템 쓰기는 막고(근사 — 정품은 아이템마다 wn.a(cj,cq,zx)),
    // 블록 놓기는 아래에서 CanPlaceOn 으로 본다
    let adventure = srv.players[i].mode == 2;
    if adventure && held_block(&held) == 0 {
        resend(srv);
        return;
    }
    // 블록이 아닌 아이템을 블록에 쓰기 (부싯돌·괭이·물감…) — 폭죽은 누른 자리(블록 + 커서)에 (zo.a)
    if crate::firework::use_on_block(srv, i, &held, (x as f64 + cur.0 as f64, y as f64 + cur.1 as f64, z as f64 + cur.2 as f64)) {
        resend(srv);
        return;
    }
    if crate::vehicle::use_on_block(srv, i, &held, x, y, z) || crate::lead::use_on_block(srv, i, &held, x, y, z) || crate::hanging::use_item_on_block(srv, i, &held, x, y, z, face) || crate::armorstand::use_item_on_block(srv, i, &held, x, y, z, face) || crate::clickable::record_on_block(srv, i, &held, x, y, z) || crate::flat::use16::item_on_block(srv, i, &held, (x, y, z)) || crate::items::use_on_block(srv, i, &held, x, y, z, face) {
        resend(srv);
        return;
    }
    // yv ItemBucket 은 onItemUse 를 덮지 않는다 (zw.a 기본 false) — 물·용암은 뒤따르는 C08 255 (items::use_item → yv.a) 가 놓는다.
    // 예전엔 여기서 ItemBlock 처럼 놓아 물 블록 기본 소리(step.stone) 놓는 소리가 났다
    if matches!(held.id, 326 | 327) {
        resend(srv);
        return;
    }
    let clicked = srv.world.get(x, y, z);
    let Some(pl) = place::placement(held.id, held.damage, clicked, face, cur, srv.players[i].yaw) else {
        resend(srv);
        return;
    };
    // 놓을 자리: 누른 칸이 바꿀 수 있는 것(풀·눈 한 겹)이면 그 칸, 아니면 면 너머
    let (px, py, pz) = if pl.at_clicked || (block::replaceable(clicked >> 4) && !(clicked >> 4 == 78 && clicked & 7 != 0)) {
        (x, y, z)
    } else {
        let (dx, dy, dz) = place::face_offset(face);
        (x + dx, y + dy, z + dz)
    };
    // wn.a(cj, cq, zx) canPlayerEdit: 모험이면 놓을 자리에서 면 반대쪽 칸(= 대고 놓은 블록)이 든 것의 CanPlaceOn 에 있어야
    if adventure {
        let (dx, dy, dz) = place::face_offset(face);
        let against = srv.world.get(px - dx, py - dy, pz - dz) >> 4;
        if !crate::dig::can_place_on(Some(&held), against) {
            resend(srv);
            return;
        }
    }
    let mut place_at = (px, py, pz);
    // 반 블록: 면 너머 칸에 같은 종류 반쪽이 있으면 합치기 (aax.a 의 두 번째 경로)
    let mut state = pl.state;
    if !pl.at_clicked {
        let there = srv.world.get(px, py, pz);
        if let Some(double) = place::SLABS.iter().find(|s| s.0 == held_block(&held)).map(|s| s.1) {
            if there >> 4 == held_block(&held) && (there & 7) == (held.damage as u16 & 7) {
                state = (double << 4) | (there & 7);
                place_at = (px, py, pz);
            }
        }
    }
    let (px, py, pz) = place_at;
    if !(0..256).contains(&py) {
        resend(srv);
        return;
    }
    // 피스톤·디스펜서·드로퍼: 위/아래를 보면 그 방향 (als.a(adm,cj,pr) getFacingFromEntity)
    // ---- isrv12 ---- 1.12 명령 블록(apo: fa.a(et, vp) 그대로)·관찰자(asl: fa.a(et, vp).d() 반대) 도 같은 fa.a
    if matches!(state >> 4, 23 | 29 | 33 | 158 | 210 | 211 | 218) || (state >> 4 == 137 && crate::v1122::blocks::on()) {
        let p = &srv.players[i];
        let eye = p.y + if p.sneaking { 1.54 } else { 1.62 };
        let f = if (p.x - (px as f64 + 0.5)).abs() < 2.0 && (p.z - (pz as f64 + 0.5)).abs() < 2.0 {
            if eye - py as f64 > 2.0 {
                1u8
            } else if py as f64 - eye > 0.0 {
                0u8
            } else {
                place::opposite(place::player_facing(p.yaw))
            }
        } else {
            place::opposite(place::player_facing(p.yaw))
        };
        let f = if state >> 4 == b12::OBSERVER { place::opposite(f) } else { f };
        state = ((state >> 4) << 4) | f as u16;
    }
    let there = srv.world.get(px, py, pz);
    let merging = state >> 4 != pl.state >> 4 || pl.at_clicked;
    if !merging && !block::replaceable(there >> 4) {
        resend(srv);
        return;
    }
    // 단단한 블록은 엔티티(플레이어) 몸과 겹치면 못 놓음 (adm.a(afh, cj, boolean, cq, pk, zx) canBlockBePlaced)
    let r = block::row(state >> 4);
    if r.blocks_move && srv.players.iter().any(|p| !p.spectator() && intersects(p, px, py, pz)) {
        resend(srv);
        return;
    }
    // 받쳐야 하는 블록
    if let Some((dx, dy, dz)) = place::support(state) {
        let below = srv.world.get(px + dx, py + dy, pz + dz);
        if !supports(state, below) {
            resend(srv);
            return;
        }
    }
    // ---- blk1165 ---- 1.16 새 식물: BlockItem.canPlace → canSurvive (flat::survive16)
    if crate::flat::on() && !crate::flat::survive16::can_place(srv, (px, py, pz), state) {
        resend(srv);
        return;
    }
    if let Some((dx, dy, dz, _)) = pl.extra {
        let t = srv.world.get(px + dx, py + dy, pz + dz);
        if !block::replaceable(t >> 4) || !(0..256).contains(&(py + dy)) {
            resend(srv);
            return;
        }
    }
    if !crate::container::can_place(srv, state, px, py, pz) {
        resend(srv);
        return;
    }
    // ---- mods v6 서버 ---- BLOCK_PLACE PRE: 막으면 위 정품 거절과 같이 되돌림 (+ 놓을 칸 S23)
    if crate::v5::event::wants(srv, crate::v5::event::kind::BLOCK_PLACE, crate::v5::event::PRE) {
        let eid = srv.players[i].eid;
        let (fx, fy, fz) = place::face_offset(face);
        let ev = crate::v5::event::Event::pre(crate::v5::event::kind::BLOCK_PLACE, vec![eid as f64, px as f64, py as f64, pz as f64, state as f64, (px - fx) as f64, (py - fy) as f64, (pz - fz) as f64]);
        if crate::v5::event::pre(srv, ev).0 {
            srv.send_block(i, px, py, pz);
            if let Some((dx, dy, dz, _)) = pl.extra {
                srv.send_block(i, px + dx, py + dy, pz + dz);
            }
            resend(srv);
            return;
        }
    }
    if state == ((19 << 4) | 1) && srv.world.dim == -1 && crate::v1122::blocks::on() {
        state = 19 << 4;
        crate::v1122::block_tick::emit_sizzle(srv, px as f64 + 0.5, py as f64 + 0.5, pz as f64 + 0.5, 0.5, 0.5, 0.5, 8);
    }
    set_block(srv, px, py, pz, state);
    // ---- isflat ---- 1.16 새 아이템: 정품 getStateForPlacement 속성 규칙·벽 변형·물 잠김·문 위 칸
    crate::flat::place::after(srv, i, held.id, (px, py, pz), state, there, face, cur);
    // ---- mods v5 3단계 ---- afh.a(adm, cj, alz, pr, zx) onBlockPlacedBy
    if state >> 4 >= crate::v5::block::BLOCK_FIRST {
        let eid = srv.players[i].eid;
        crate::v5::logic::fire(srv, crate::v5::block::hook::PLACED_BY, px, py, pz, state, eid, face as i32);
    }
    if matches!(state >> 4, 93 | 94 | 149 | 150) {
        crate::redstone_diode::diode_placed(srv, px, py, pz);
    }
    // akj.a(adm, cj, alz, pr, zx) onBlockPlacedBy
    if state >> 4 == 131 {
        crate::redstone_sensor::hook_placed(srv, px, py, pz);
    }
    crate::container::on_placed(srv, i, px, py, pz, &held);
    // ---- isrv12b ---- ItemBlock.a(…) 놓기 성공 → m.? placed_block
    crate::v1122::advance::placed(srv, i, state >> 4);
    // ---- isrv12b ---- aip.a(…) onItemUse 성공(SUCCESS) → ☃.b(qs.b(this.e)) stat.useItem (1.12.2 는 블록 아이템도 센다, 창작도)
    if crate::v1122::item::on() {
        if let Some(r) = crate::block::item(held.id as i32) {
            if !r.name.is_empty() {
                srv.add_stat(i, &format!("stat.useItem.minecraft.{}", r.name), 1);
            }
        }
    }
    // ---- isrv12b ---- apo.a(…, vp, aip) onBlockPlacedBy (1.12.2 명령 블록)
    if crate::v1122::blocks::on() && crate::commandblock::is_cb(state >> 4) {
        let p = crate::redstone_power::is_block_powered(srv, px, py, pz);
        crate::commandblock::placed12(srv, px, py, pz, &held, p);
    }
    // ---- fix12s-struct ---- aul.a onBlockPlacedBy (1.12 구조물 블록 타일 + author)
    if crate::v1122::blocks::on() && state >> 4 == crate::v1122::structblock::BLOCK {
        crate::v1122::structblock::placed(srv, i, px, py, pz);
    }
    crate::mob::wither::skull_placed(srv, i, px, py, pz, &held);
    // ---- fin1165 ---- 현수막 타일 (alj TileEntityBanner.a(zx): Base = 아이템 손상값, 무늬 = BlockEntityTag.Patterns)
    if held.id == 425 && matches!(srv.world.get(px, py, pz) >> 4, 176 | 177) {
        let mut c = crate::nbt::Compound::new();
        c.set("id", crate::nbt::Tag::Str("Banner".into()));
        c.set("x", crate::nbt::Tag::Int(px));
        c.set("y", crate::nbt::Tag::Int(py));
        c.set("z", crate::nbt::Tag::Int(pz));
        let bet = held.tag.as_ref().and_then(|t| t.compound("BlockEntityTag"));
        c.set("Base", crate::nbt::Tag::Int(bet.and_then(|b| b.get("Base").and_then(|t| t.int())).map(|v| v as i32).unwrap_or(held.damage as i32 & 15)));
        if let Some(pats) = bet.and_then(|b| b.get("Patterns")).cloned() {
            c.set("Patterns", pats);
        }
        crate::tile::put_nbt(srv, px, py, pz, c);
    }
    // ---- mods v6 서버 ---- BLOCK_PLACE POST
    if crate::v5::event::wants(srv, crate::v5::event::kind::BLOCK_PLACE, crate::v5::event::POST) {
        let eid = srv.players[i].eid;
        let (fx, fy, fz) = place::face_offset(face);
        crate::v5::event::fire(srv, crate::v5::event::Event::post(crate::v5::event::kind::BLOCK_PLACE, vec![eid as f64, px as f64, py as f64, pz as f64, state as f64, (px - fx) as f64, (py - fy) as f64, (pz - fz) as f64]));
        if i >= srv.players.len() {
            return;
        }
    }
    if let Some((dx, dy, dz, extra)) = pl.extra {
        let mut e = extra;
        // 문 경첩 (zb.a): 왼쪽(rotateY) 이웃 쪽이 더 막혔거나 오른쪽에 문이 있으면 RIGHT
        if matches!(state >> 4, 64 | 71 | 193..=197) {
            let facing = place::player_facing(srv.players[i].yaw);
            let (lx, _, lz) = place::face_offset(place::rotate_y(facing));
            let (rx, _, rz) = (-lx, 0, -lz);
            let solid = |srv: &Server, x: i32, y: i32, z: i32| block::row(srv.world.get(x, y, z) >> 4).opaque_cube as i32;
            let right_solid = solid(srv, px + rx, py, pz + rz) + solid(srv, px + rx, py + 1, pz + rz);
            let left_solid = solid(srv, px + lx, py, pz + lz) + solid(srv, px + lx, py + 1, pz + lz);
            let door = |srv: &Server, x: i32, y: i32, z: i32| srv.world.get(x, y, z) >> 4 == state >> 4;
            let door_r = door(srv, px + rx, py, pz + rz) || door(srv, px + rx, py + 1, pz + rz);
            let door_l = door(srv, px + lx, py, pz + lz) || door(srv, px + lx, py + 1, pz + lz);
            if (door_r && !door_l) || left_solid > right_solid {
                e |= 1;
            }
            if crate::flat::on() {
                e = (e & !1) | (crate::flat::place::hinge_old(srv, (px, py, pz), srv.players[i].yaw, face, cur, state >> 4) == "right") as u16;
            }
        }
        set_block(srv, px + dx, py + dy, pz + dz, e);
    }
    if matches!(state >> 4, 63 | 68) {
        crate::tile::open_sign(srv, i, px, py, pz);
    }
    // ---- fin1165 ---- 옛 번호 블록 아이템도 놓인 1.16 블록 이름 = 정품 BlockItem 의 블록 (색 침대·나무·머리·금 간 모루·돌 반 블록·화분 …)
    crate::flat::place::after_old(srv, i, held.id, held.damage, (px, py, pz), pl.extra.map(|(dx, dy, dz, _)| (px + dx, py + dy, pz + dz)));
    // 놓는 소리 (정품 yo.java:38 ItemBlock.onItemUse → adm.a(x+.5,y+.5,z+.5, H.b(), (H.d()+1)/2, H.e()*0.8)
    // → lb.java:29 WorldManager: 놓은 사람 포함 16칸(음량>1 이면 16×음량) 안 모두에게 S29).
    // 정품 클라의 RenderGlobal.playSound(bfr.java:1964)는 비어 있어 놓은 사람도 서버 S29 로만 듣는다 (cmp1030 S4).
    place_sound(srv, px, py, pz, pl.state >> 4);
    if !srv.players[i].creative() {
        let p = &mut srv.players[i];
        let slot = &mut p.inv.main[held_slot];
        if let Some(it) = slot {
            if matches!(it.id, 326 | 327) {
                *slot = Some(Item::new(325, 1, 0));
            } else {
                it.count -= 1;
                if it.count <= 0 {
                    *slot = None;
                }
            }
        }
    }
    resend(srv);
}

/// 블록 id → (놓는 소리, 음량, 피치) — 정품 afh.b(StepSound) 표 (data/blocksound189.json, 클라 sound.rs 와 같은 표)
pub(crate) fn block_place_sound(id: u16) -> Option<(String, f32, f32)> {
    static T: std::sync::OnceLock<std::collections::HashMap<u16, (String, f32, f32)>> = std::sync::OnceLock::new();
    let t = T.get_or_init(|| {
        let v: serde_json::Value = serde_json::from_str(include_str!("../../../../data/blocksound189.json")).expect("blocksound189.json");
        let mut m = std::collections::HashMap::new();
        for b in v["blocks"].as_array().into_iter().flatten() {
            let (Some(id), Some(place)) = (b["id"].as_u64(), b["place"].as_str()) else { continue };
            m.insert(id as u16, (place.to_string(), b["volume"].as_f64().unwrap_or(1.0) as f32, b["pitch"].as_f64().unwrap_or(1.0) as f32));
        }
        m
    });
    t.get(&id).cloned()
}

/// S29 놓는 소리 패킷 (gs: 좌표 ×8 int, 음량 float, 피치 ×63 바이트) — 바이트를 시험에서 본다
pub(crate) fn place_sound_packet(x: i32, y: i32, z: i32, id: u16) -> Option<(Out, f32)> {
    let (name, vol, pitch) = block_place_sound(id)?;
    let (v, p) = ((vol + 1.0) / 2.0, pitch * 0.8);
    let mut o = Out::id(0x29);
    o.string(&name)
        .i32(((x as f64 + 0.5) * 8.0) as i32)
        .i32(((y as f64 + 0.5) * 8.0) as i32)
        .i32(((z as f64 + 0.5) * 8.0) as i32)
        .f32(v)
        .u8(((p * 63.0) as i32).clamp(0, 255) as u8);
    Some((o, v))
}

pub(super) fn place_sound(srv: &Server, x: i32, y: i32, z: i32, id: u16) {
    let Some((o, v)) = place_sound_packet(x, y, z, id) else { return };
    // ServerConfigurationManager.sendToAllNear: 거리² < d², d = 음량>1 ? 16×음량 : 16
    let d = if v > 1.0 { 16.0 * v as f64 } else { 16.0 };
    let (cx, cy, cz) = (x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.5);
    for p in &srv.players {
        if p.joined && (p.x - cx).powi(2) + (p.y - cy).powi(2) + (p.z - cz).powi(2) < d * d {
            p.conn.send_raw(o.0.clone());
        }
    }
}

#[cfg(test)]
mod cmp1030_place_sound {
    /// 정품 캡처(srv/v3): 흙을 (-300,101,203)에 놓으면 S29 "dig.gravel" x=-2396 y=812 z=1628 음량 1.0 피치 0.8×63=50
    #[test]
    fn dirt_place_sound_matches_vanilla_capture() {
        let (o, v) = super::place_sound_packet(-300, 101, 203, 3).unwrap();
        assert_eq!(v, 1.0);
        let mut want = vec![0x29u8, 10];
        want.extend_from_slice(b"dig.gravel");
        for n in [-2396i32, 812, 1628] {
            want.extend_from_slice(&n.to_be_bytes());
        }
        want.extend_from_slice(&1.0f32.to_be_bytes());
        want.push(50);
        assert_eq!(o.0, want);
        // 유리는 깨는 소리와 달리 step.stone 으로 놓는다 (afh.java 유리 StepSound)
        assert_eq!(super::block_place_sound(20).unwrap().0, "step.stone");
    }
}

pub(super) fn held_block(it: &Item) -> u16 {
    place::item_block(it.id).unwrap_or(0)
}

/// 플레이어 몸(0.6×1.8)과 칸이 겹치는가
pub(super) fn intersects(p: &crate::player::Player, x: i32, y: i32, z: i32) -> bool {
    let q = p.bb();
    let (x0, x1) = (q.min.x, q.max.x);
    let (y0, y1) = (q.min.y, q.max.y);
    let (z0, z1) = (q.min.z, q.max.z);
    x1 > x as f64 && x0 < x as f64 + 1.0 && y1 > y as f64 && y0 < y as f64 + 1.0 && z1 > z as f64 && z0 < z as f64 + 1.0
}
