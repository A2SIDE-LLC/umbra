//! 서버 쪽 블록 파기 판정 (정품 lg ItemInWorldManager — 서바이벌·모험 갈래).
//! C07 status 0 = lg.a(cj, cq) onBlockClicked, 2 = lg.a(cj) blockRemoving, 1 = lg.e() cancelDestroyingBlock,
//! 매 틱 lg.a() updateBlockRemoving (lf.l 첫 줄 `this.c.a()`). 진행은 adm.c(eid, cj, 단계) → lb.b: 같은 차원 다른 사람
//! 중 거리² < 1024 에게 S25(fs). 상대 단단함 = afh.a(wn, adm, cj): 힘 / 단단함 / (캘 수 있으면 30 아니면 100),
//! 힘 = wn.a(afh) (도구 힘 + 효율 i²+1, 성급함 ×(1+(세기+1)×0.2), 피로 0.3/0.09/0.0027/8.1E-4, 눈이 물 속 + 물갈퀴 없음 /5, 공중 /5).
//! 도구 표는 클라와 같은 정품 덤프 (src/dig_table.rs).

use crate::proto::{Item, Out};
use crate::server::Server;

#[path = "dig_table.rs"]
#[allow(dead_code)]
pub(crate) mod table; // ---- mods v5 4단계 ---- v5 도구가 같은 덤프에서 값을 고른다 (v5/item.rs)

type Pos = (i32, i32, i32);

/// lg 의 파기 상태
#[derive(Debug, Clone)]
pub struct Dig {
    /// lg.g curblockDamage (lg.a() 마다 +1)
    pub ticks: i32,
    /// lg.d isDestroyingBlock
    destroying: bool,
    /// lg.e initialDamage
    start: i32,
    /// lg.f destroyPos
    pos: Pos,
    /// lg.h receivedFinishDiggingPacket
    delayed: bool,
    /// lg.i delayedDestroyPos
    delayed_pos: Pos,
    /// lg.j initialBlockDamage
    delayed_start: i32,
    /// lg.k durabilityRemainingOnBlock
    progress: i32,
}

impl Default for Dig {
    fn default() -> Self {
        Dig { ticks: 0, destroying: false, start: 0, pos: (0, 0, 0), delayed: false, delayed_pos: (0, 0, 0), delayed_start: 0, progress: -1 }
    }
}

/// zw.a(zx, afh) getStrVsBlock 와 zw.b(afh) canHarvestBlock (정품 덤프 표)
pub fn tool(held: Option<&Item>, block: u16) -> (f32, bool) {
    // ---- isflat ---- 1.16.5 모드 확장 블록: 정품 1.16 bmb.a/b 덤프 (블록의 첫 상태 — 상태마다 다른 블록은 없음, 덤프로 확인)
    if crate::flat::row(block).is_some() {
        return crate::flat::tool(held, block << 4);
    }
    // ---- mods v5 2단계 ---- v5 블록: 등록 데이터의 도구·등급 (클라 play.rs 와 같은 v5::block::strength)
    if let Some(d) = crate::v5::block::def(block) {
        return crate::v5::block::strength(&d, held.map(|h| h.id as i32));
    }
    // ---- blk1165 ---- 1.16.5 모드 옛 블록: 정품 1.16 도구 표 (v5 도구를 든 것은 아래 v5 갈래 — 1.16 이름이 없다)
    if let Some(r) = crate::flat::dig16::row(block).filter(|_| held.map_or(true, |h| crate::v5::item::tool_vs_block(h.id as i32, block).is_none())) {
        return crate::flat::dig16::tool(r, held);
    }
    // ---- mods v5 4단계 ---- v5 도구로 정품 블록: 같은 종류 정품 도구의 덤프 값 (v5::item::vanilla_block — za/aag/yl/aaq/aay)
    if let Some(r) = held.and_then(|h| crate::v5::item::tool_vs_block(h.id as i32, block)) {
        return r;
    }
    let e = held.and_then(|st| table::TOOL.iter().find(|e| e.0 == st.id as u16 && e.1 == block));
    (e.map(|e| e.2).unwrap_or(1.0), e.is_some_and(|e| e.3))
}

/// wn.b(afh) canHarvestBlock: 재질이 도구 없이 되거나(arm.l()) 든 것이 캘 수 있으면
pub fn can_harvest(held: Option<&Item>, block: u16) -> bool {
    // ---- blk1165 ---- 1.16.5 모드: tool() 둘째 값이 requiresCorrectToolForDrops 까지 (flat::dig16)
    if block >= crate::v5::BLOCK_MIN || (crate::flat::dig16::row(block).is_some() && crate::v5::block::def(block).is_none()) {
        // ---- isflat ---- 확장 블록도 tool() 이 정품 값 (requiresCorrectToolForDrops 포함)
        return tool(held, block).1;
    }
    !table::NEED_TOOL.contains(&block) || tool(held, block).1
}

/// wn.a(afh) getToolDigEfficiency
pub fn dig_speed(srv: &Server, i: usize, block: u16) -> f32 {
    let p = &srv.players[i];
    let held = p.inv.held_item();
    let mut f = tool(held, block).0;
    if f > 1.0 {
        // ack.c(pr) 효율(32) — 든 것
        let lvl = crate::enchant::level(held, 32);
        if lvl > 0 && held.is_some() {
            f += (lvl * lvl + 1) as f32;
        }
    }
    if let Some(a) = crate::potion::amplifier(p.eid, 3) {
        f *= 1.0 + (a + 1) as f32 * 0.2;
    }
    if let Some(a) = crate::potion::amplifier(p.eid, 4) {
        f *= match a {
            0 => 0.3,
            1 => 0.09,
            2 => 0.0027,
            _ => 8.1E-4,
        };
    }
    // ack.j(pr) aquaAffinity: 든 것 + 갑옷 중 가장 높은 물갈퀴(6)
    let aqua = std::iter::once(held).chain(p.inv.armor.iter().map(|a| a.as_ref())).map(|s| crate::enchant::level(s, 6)).max().unwrap_or(0) > 0;
    if crate::player_env::eyes_in_water(srv, i) && !aqua {
        f /= 5.0;
    }
    if !p.on_ground {
        f /= 5.0;
    }
    f
}

/// afh.a(wn, adm, cj) getPlayerRelativeBlockHardness
pub fn relative_hardness(srv: &Server, i: usize, state: u16) -> f32 {
    let id = state >> 4;
    // ---- blk1165 ---- 1.16.5 모드: 정품 1.16 getDestroySpeed (옛 블록도)
    let h = crate::flat::dig16::row(id).filter(|_| crate::v5::block::def(id).is_none()).map(|r| r.hardness).unwrap_or_else(|| crate::block::row(id).hardness);
    if h < 0.0 {
        return 0.0;
    }
    let held = srv.players[i].inv.held_item();
    let f = dig_speed(srv, i, id);
    if !can_harvest(held, id) {
        f / h / 100.0
    } else {
        f / h / 30.0
    }
}

/// zx.c(afh) canDestroy: 태그 CanDestroy(문자열 목록)에 afh.b(이름) 가 같은 블록이 있나
pub fn can_destroy(held: Option<&Item>, block: u16) -> bool {
    named_list(held, "CanDestroy", block)
}

/// zx.d(afh) canPlaceOn
pub fn can_place_on(held: Option<&Item>, block: u16) -> bool {
    named_list(held, "CanPlaceOn", block)
}

fn named_list(held: Option<&Item>, key: &str, block: u16) -> bool {
    let Some(tag) = held.and_then(|h| h.tag.as_ref()) else { return false };
    match tag.get(key) {
        Some(crate::nbt::Tag::List(8, v)) => v.iter().filter_map(|t| t.str()).any(|s| crate::cmd_build::block_or_id(s).is_some_and(|(b, _)| b == block)),
        _ => false,
    }
}

/// adp.a.c() 모험·관전 + wn.cn() allowEdit 거짓이면 든 것이 CanDestroy 로 허락해야 (lg.a(cj,cq) 92-104, lg.b 167-178)
pub fn adventure_blocked(srv: &Server, i: usize, block: u16) -> bool {
    let p = &srv.players[i];
    if p.mode == 3 {
        return true;
    }
    if p.mode == 2 {
        return !can_destroy(p.inv.held_item(), block);
    }
    false
}

/// adm.c(eid, cj, int) sendBlockBreakProgress → lb.b: 같은 차원, 부수는 사람 아님, 거리² < 1024
fn send_progress(srv: &Server, i: usize, pos: Pos, stage: i32) {
    let eid = srv.players[i].eid;
    let mut o = Out::id(0x25);
    o.varint(eid).pos(pos.0, pos.1, pos.2).i8(stage as i8);
    for (j, p) in srv.players.iter().enumerate() {
        if j == i || !p.joined {
            continue;
        }
        let (dx, dy, dz) = (pos.0 as f64 - p.x, pos.1 as f64 - p.y, pos.2 as f64 - p.z);
        if dx * dx + dy * dy + dz * dz < 1024.0 {
            p.conn.send_raw(o.0.clone());
        }
    }
}

/// lg.a() updateBlockRemoving (lf.l 첫 줄)
pub fn tick(srv: &mut Server, i: usize) {
    srv.players[i].dig.ticks += 1;
    let d = srv.players[i].dig.clone();
    if d.delayed {
        let elapsed = d.ticks - d.delayed_start;
        let state = srv.world.get(d.delayed_pos.0, d.delayed_pos.1, d.delayed_pos.2);
        if state >> 4 == 0 {
            srv.players[i].dig.delayed = false;
        } else {
            let f = relative_hardness(srv, i, state) * (elapsed + 1) as f32;
            let k = (f * 10.0) as i32;
            if k != d.progress {
                send_progress(srv, i, d.delayed_pos, k);
                srv.players[i].dig.progress = k;
            }
            if f >= 1.0 {
                srv.players[i].dig.delayed = false;
                harvest(srv, i, d.delayed_pos);
            }
        }
    } else if d.destroying {
        let state = srv.world.get(d.pos.0, d.pos.1, d.pos.2);
        if state >> 4 == 0 {
            send_progress(srv, i, d.pos, -1);
            let g = &mut srv.players[i].dig;
            g.progress = -1;
            g.destroying = false;
        } else {
            let elapsed = d.ticks - d.start;
            // 정품은 단단함을 lg.i(늦은 자리) 로 잰다 — afh.g 가 자리와 무관한 블록은 같은 값
            let f = relative_hardness(srv, i, state) * (elapsed + 1) as f32;
            let k = (f * 10.0) as i32;
            if k != d.progress {
                send_progress(srv, i, d.pos, k);
                srv.players[i].dig.progress = k;
            }
        }
    }
}

/// lg.a(cj, cq) 서바이벌·모험 갈래 (extinguish 는 tick.rs 가 먼저 했다). 블록이 바로 부서졌으면 true
pub fn start(srv: &mut Server, i: usize, pos: Pos, clicked: impl FnOnce(&mut Server)) -> bool {
    let state = srv.world.get(pos.0, pos.1, pos.2);
    srv.players[i].dig.start = srv.players[i].dig.ticks;
    let mut f = 1.0f32;
    let id = state >> 4;
    if id != 0 {
        // afh.a(adm, cj, wn) onBlockClicked 뒤 상대 단단함 (누른 동작이 블록을 바꿀 수 있다)
        clicked(srv);
        // 정품 ☃ 는 누르기 전에 읽은 블록 그대로 (afh 객체) — 단단함도 그 블록으로
        f = relative_hardness(srv, i, state);
    }
    if id != 0 && f >= 1.0 {
        harvest(srv, i, pos);
        true
    } else {
        let g = &mut srv.players[i].dig;
        g.destroying = true;
        g.pos = pos;
        let k = (f * 10.0) as i32;
        g.progress = k;
        send_progress(srv, i, pos, k);
        false
    }
}

/// lg.a(cj) blockRemoving (C07 status 2)
pub fn finish(srv: &mut Server, i: usize, pos: Pos) {
    let d = srv.players[i].dig.clone();
    if pos != d.pos {
        return;
    }
    let elapsed = d.ticks - d.start;
    let state = srv.world.get(pos.0, pos.1, pos.2);
    if state >> 4 == 0 {
        return;
    }
    let f = relative_hardness(srv, i, state) * (elapsed + 1) as f32;
    if f >= 0.7 {
        srv.players[i].dig.destroying = false;
        send_progress(srv, i, pos, -1);
        harvest(srv, i, pos);
    } else if !d.delayed {
        let g = &mut srv.players[i].dig;
        g.destroying = false;
        g.delayed = true;
        g.delayed_pos = pos;
        g.delayed_start = d.start;
    }
}

/// lg.e() cancelDestroyingBlock (C07 status 1)
pub fn cancel(srv: &mut Server, i: usize) {
    srv.players[i].dig.destroying = false;
    let pos = srv.players[i].dig.pos;
    send_progress(srv, i, pos, -1);
}

/// lg.b(cj) tryHarvestBlock (서바이벌·모험): 모험이면 CanDestroy, 부순 뒤 든 것 onBlockDestroyed·0개면 없앰,
/// 캘 수 있을 때만 떨굼 (afh.a harvestBlock)
pub fn harvest(srv: &mut Server, i: usize, pos: Pos) -> bool {
    let state = srv.world.get(pos.0, pos.1, pos.2);
    if adventure_blocked(srv, i, state >> 4) {
        return false;
    }
    if state >> 4 == 0 {
        return false;
    }
    // ---- mods v6 서버 ---- BLOCK_BREAK PRE: 막으면 tryHarvestBlock 이 false (그 칸 S23·타일 S35 로 클라를 되돌림)
    if crate::v5::event::block_break_pre(srv, i, pos.0, pos.1, pos.2) {
        return false;
    }
    crate::tick::break_block(srv, pos.0, pos.1, pos.2, Some(i), true);
    crate::v5::event::block_break_post(srv, i, pos.0, pos.1, pos.2, state);
    true
}

/// zx.a(adm, afh, cj, wn) → zw.a(...) onBlockDestroyed: 도구가 닳는 양 (None = 안 닳음)
/// yg(삽·곡괭이·도끼) 단단함 ≠ 0 이면 1, aay(칼) 단단함 ≠ 0 이면 2, aap(가위) 나뭇잎 재질·거미줄·풀·덩굴·철사·양털은 늘 1
pub fn tool_wear(item: i16, block: u16) -> Option<i32> {
    // ---- blk1165 ---- 1.16.5 모드: DiggerItem.mineBlock (bkx) — 곡괭이·도끼·삽·괭이(1.16 은 괭이도 DiggerItem) 1, SwordItem.mineBlock (bnh) 2,
    // 조건 getDestroySpeed ≠ 0 (정품 1.16 단단함). 네더라이트 도구가 안 닳던 것
    if let Some(n) = crate::flat::dig16::row(block).and_then(|r| crate::flat::held_name16(item, 0).map(|n| (r, n))).filter(|_| crate::v5::item::tool(item as i32).is_none()) {
        let (r, name) = n;
        let hard = r.hardness != 0.0;
        if ["_pickaxe", "_axe", "_shovel", "_hoe"].iter().any(|x| name.ends_with(x)) {
            return hard.then_some(1);
        }
        if name.ends_with("_sword") {
            return hard.then_some(2);
        }
    }
    let hard = crate::block::row(block).hardness != 0.0;
    // ---- mods v5 4단계 ---- v5 도구: za.a(…) onBlockDestroyed 1 · aay 칼 2 (단단함 ≠ 0)
    if let Some(t) = crate::v5::item::tool(item as i32) {
        return hard.then_some(if t.kind == crate::v5::item::ToolKind::Sword { 2 } else { 1 });
    }
    match item {
        256 | 269 | 273 | 277 | 284 | 257 | 270 | 274 | 278 | 285 | 258 | 271 | 275 | 279 | 286 if hard => Some(1),
        267 | 268 | 272 | 276 | 283 if hard => Some(2),
        359 if matches!(block, 18 | 161 | 30 | 31 | 106 | 132 | 35) => Some(1),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
