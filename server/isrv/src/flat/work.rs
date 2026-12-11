//! ---- isflat ---- 1.16.5 모드 확장 블록 누르기 (Block.use): 작업 블록 창 열기. 창 안 동작은 container/flat.rs · furnace.rs
//! 정품: BlastFurnaceBlock·SmokerBlock.openContainer (메뉴 blast_furnace·smoker, 제목 container.blast_furnace·container.smoker) ·
//! SmithingTableBlock.use (메뉴 smithing, 제목 container.upgrade) · StonecutterBlock.use (메뉴 stonecutter, 제목 container.stonecutter). 그 밖의 새 블록은 누르기 동작 없음(놓기로 이어짐) — 「다음」 표.

use crate::server::Server;

/// 확장 블록을 눌렀다. true = 처리함(놓기 안 함)
pub fn activate(srv: &mut Server, i: usize, x: i32, y: i32, z: i32) -> bool {
    let Some((b, _)) = super::ext(srv.world.get(x, y, z)) else { return false };
    if srv.players[i].sneaking && srv.players[i].inv.held_item().is_some() {
        return false;
    }
    let p = (x, y, z);
    // ---- bug1165 ---- 단추·다락문·문·울타리 문 (flat/redstone.rs)
    if let Some(r) = super::redstone::activate(srv, i, x, y, z) {
        return r;
    }
    // ---- blk1165 ---- 통·숫돌·베틀·지도 제작대·독서대·퇴비통·리스폰 정박기·열매 덤불·모닥불 (flat/use16.rs)
    if let Some(r) = super::use16::activate(srv, i, p) {
        return r;
    }
    // SignBlock.use: 서버는 늘 SUCCESS (executeClickCommands) — 놓기로 안 이어짐
    if b.local().ends_with("_sign") {
        return crate::tile::sign_click(srv, i, x, y, z);
    }
    match b.local() {
        "blast_furnace" => crate::container::flat::open_cook(srv, i, p, "minecraft:blast_furnace", "container.blast_furnace"),
        "smoker" => crate::container::flat::open_cook(srv, i, p, "minecraft:smoker", "container.smoker"),
        "smithing_table" => crate::container::flat::open_smithing(srv, i, p),
        "stonecutter" => crate::container::flat::open_cutter(srv, i, p),
        // ---- raid1165 ---- buk BeehiveBlock.use · bum BellBlock.use
        "beehive" | "bee_nest" => crate::mob::hive::use_block(srv, i, p),
        "bell" => crate::mob::raid::ring(srv, Some(i), p),
        _ => false,
    }
}
