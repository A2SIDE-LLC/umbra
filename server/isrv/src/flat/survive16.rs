//! ---- blk1165 ---- 1.16.5 모드: 1.9~1.16 새 식물의 받침 검사 (Block.canSurvive · updateShape). 전에는 규칙이 없어
//! 받침을 부숴도 대나무·열매 덤불·균류·뿌리·덩굴이 공중에 그대로 떠 있고, 기반암 위에도 놓였다 (dig2: 정품은 기반암 위 /setblock 대나무가
//! 1틱 뒤 부서져 떨어짐, 우리는 그대로).
//!
//! 대조한 정품 1.16.5:
//! - buu BushBlock.mayPlaceOn: 잔디·흙·거친 흙·회백토·농지 (bup.i·j·k·l·bX) · updateShape: 못 버티면 곧바로 AIR (→ destroyBlock, 떨굼)
//!   - cau SweetBerryBushBlock · 1.14 꽃 (cornflower·lily_of_the_valley) 은 그대로
//!   - bwx FungusBlock: + 나일리움 태그(aed.ao)·균사체(dT)·영혼 흙(cN) · bzk RootsBlock·byk NetherSproutsBlock: + 나일리움·영혼 흙
//!   - cbu WitherRoseBlock: + 네더랙(cL)·영혼 모래(cM)·영혼 흙(cN)
//! - btv BambooSaplingBlock: 아래가 bamboo_plantable_on 태그(aed.ac) · 못 버티면 곧바로 AIR
//! - btu BambooBlock: 같은 태그 · 못 버티면 1틱 예약 → tick 에서 destroyBlock(떨굼)
//! - bxf GrowingPlantBlock (뒤틀린·흐느끼는 덩굴과 줄기): 자라는 반대쪽 칸이 같은 덩굴이거나 그 면이 단단함(isFaceSturdy) ·
//!   못 버티면 1틱 예약 → destroyBlock
//! - ya SetBlockCommand → ef BlockInput.place: Block.updateFromNeighbourShapes — 덤불류가 공기가 되면 원래 상태 그대로, 대나무·덩굴은 1틱 예약
//!
//! 단단한 면: 새 블록은 정품 모양 표(getShape) 의 그 면을 다 덮는 상자, 옛 블록은 Umbra 받침 규칙(opaque_cube 또는 solid+막음) —
//! 정품 getBlockSupportShape 와 다른 블록(눈 층·영혼 모래 등)은 미확인.
//! 아직 없는 것 (미완): 등불(canSupportCenter)·영혼 횃불·새 나무 문·누름판·단추·표지판, 켈프·해초·산호, 비계.

use crate::server::Server;

type Pos = (i32, i32, i32);

const DIRT: [&str; 5] = ["grass_block", "dirt", "coarse_dirt", "podzol", "farmland"];
const BAMBOO_ON: [&str; 9] = ["sand", "red_sand", "bamboo", "bamboo_sapling", "gravel", "dirt", "grass_block", "podzol", "coarse_dirt"];

fn name_of(raw: u16) -> &'static str {
    super::props_of(super::state16(raw)).map(|(n, _)| n.trim_start_matches("minecraft:")).unwrap_or("")
}

/// raw 블록의 `face` 쪽 면이 단단한가 (dy = +1 윗면, -1 아랫면)
fn sturdy(raw: u16, dy: i32) -> bool {
    if let Some(st) = super::st(raw) {
        let t = super::table();
        let Some(boxes) = t.shapes.get(st.shape as usize) else { return false };
        return boxes.iter().any(|b| b[0] <= 0.0 && b[2] <= 0.0 && b[3] >= 1.0 && b[5] >= 1.0 && if dy > 0 { b[4] >= 1.0 } else { b[1] <= 0.0 });
    }
    let r = crate::block::row(raw >> 4);
    r.opaque_cube || r.solid && r.blocks_move
}

/// 윗면이 단단한가 (비계 거리 — place.rs)
pub fn sturdy_up(raw: u16) -> bool {
    sturdy(raw, 1)
}

/// 규칙이 있는 블록이면 Some((버티나, 예약 틱으로 부수나))
pub fn check(srv: &Server, p: Pos, raw: u16) -> Option<(bool, bool)> {
    let n = name_of(raw);
    let below = || srv.world.get(p.0, p.1 - 1, p.2);
    let bn = || name_of(below());
    let dirt = |b: &str| DIRT.contains(&b);
    Some(match n {
        "sweet_berry_bush" | "cornflower" | "lily_of_the_valley" => (dirt(bn()), false),
        "wither_rose" => {
            let b = bn();
            (dirt(b) || matches!(b, "netherrack" | "soul_sand" | "soul_soil"), false)
        }
        "crimson_fungus" | "warped_fungus" => {
            let b = bn();
            (dirt(b) || matches!(b, "crimson_nylium" | "warped_nylium" | "mycelium" | "soul_soil"), false)
        }
        "crimson_roots" | "warped_roots" | "nether_sprouts" => {
            let b = bn();
            (dirt(b) || matches!(b, "crimson_nylium" | "warped_nylium" | "soul_soil"), false)
        }
        "bamboo_sapling" => (BAMBOO_ON.contains(&bn()), false),
        "bamboo" => (BAMBOO_ON.contains(&bn()), true),
        "twisting_vines" | "twisting_vines_plant" => {
            let b = below();
            (matches!(name_of(b), "twisting_vines" | "twisting_vines_plant") || sturdy(b, 1), true)
        }
        "weeping_vines" | "weeping_vines_plant" => {
            let a = srv.world.get(p.0, p.1 + 1, p.2);
            (matches!(name_of(a), "weeping_vines" | "weeping_vines_plant") || sturdy(a, -1), true)
        }
        _ => return None,
    })
}

/// neighborChanged 갈래 (tick/update.rs): 못 버티면 곧바로 부수거나 1틱 예약
pub fn neighbor(srv: &mut Server, x: i32, y: i32, z: i32) {
    let raw = srv.world.get(x, y, z);
    if let Some((false, tick)) = check(srv, (x, y, z), raw) {
        if tick {
            crate::tick::schedule(srv, x, y, z, raw >> 4, 1);
        } else {
            crate::tick::break_block(srv, x, y, z, None, true);
        }
    }
}

/// 예약 틱 (use16::scheduled 에서): 대나무·덩굴 tick → 못 버티면 destroyBlock(떨굼). 처리했으면 true
pub fn scheduled(srv: &mut Server, p: Pos) -> bool {
    let raw = srv.world.get(p.0, p.1, p.2);
    match check(srv, p, raw) {
        Some((false, true)) => {
            crate::tick::break_block(srv, p.0, p.1, p.2, None, true);
            true
        }
        Some((_, true)) => true,
        _ => false,
    }
}

/// BlockItem.canPlace → canSurvive: 놓기 전에 (use_block)
pub fn can_place(srv: &Server, p: Pos, raw: u16) -> bool {
    check(srv, p, raw).map_or(true, |(ok, _)| ok) && place_only(srv, p, raw).unwrap_or(true)
}

/// ---- fin1165 ---- 놓을 때만 보는 1.16 규칙 (제보 105 전수 대조: 정품은 잔디 위 평지에서 아래 블록들을 거절, Umbra 는 놓았다).
/// 옛 번호 식물의 1.8 받침 규칙(tick/update.rs supports)은 이웃 변화 갈래에 그대로 두고, 놓기만 정품 1.16 으로 막는다.
/// - DeadBushBlock(bvw).mayPlaceOn: 모래·붉은 모래·테라코타류·흙·거친 흙·회백토 (잔디 X)
/// - MushroomBlock(byh).canSurvive: 아래가 mushroom_grow_block 태그(균사체·회백토·나일리움 둘)면 됨, 아니면 getRawBrightness(pos, 0) < 13 && 아래 윗면 단단
/// - SugarCaneBlock.canSurvive: 아래가 사탕수수, 또는 흙류·모래류이고 그 옆 네 칸 중 물(유체)·서리 얼음
/// - CactusBlock.canSurvive: 옆 네 칸이 고체·용암이 아니고, 아래가 선인장·모래·붉은 모래, 위가 액체 아님
/// - WaterLilyBlockItem.useOn → PASS (블록 면에는 못 놓음) · WaterlilyBlock.mayPlaceOn: 물 원천·얼음
/// - VineBlock.getStateForPlacement: 붙을 면(옆 네 칸·위)이 하나도 없으면 null
/// - ChorusPlantBlock·ChorusFlowerBlock.canSurvive: 엔드 돌·후렴 줄기 위 (옆으로 줄기 하나 — 꽃)
/// - SeagrassBlock·KelpBlock.getStateForPlacement: 그 칸이 물 원천(양 8)이 아니면 null
fn place_only(srv: &Server, p: Pos, raw: u16) -> Option<bool> {
    let n = name_of(raw);
    let at = |dx: i32, dy: i32, dz: i32| srv.world.get(p.0 + dx, p.1 + dy, p.2 + dz);
    let water_src = |r: u16| matches!(r >> 4, 8 | 9) && r & 15 == 0;
    let water = |r: u16| matches!(r >> 4, 8 | 9) || name_of(r) == "frosted_ice";
    const SIDES: [(i32, i32); 4] = [(0, -1), (0, 1), (-1, 0), (1, 0)];
    let bn = name_of(at(0, -1, 0));
    Some(match n {
        "dead_bush" => matches!(bn, "sand" | "red_sand" | "dirt" | "coarse_dirt" | "podzol") || bn == "terracotta" || bn.ends_with("_terracotta") && !bn.ends_with("glazed_terracotta"),
        "brown_mushroom" | "red_mushroom" => {
            matches!(bn, "mycelium" | "podzol" | "crimson_nylium" | "warped_nylium") || srv.world.light(true, p.0, p.1, p.2).max(srv.world.light(false, p.0, p.1, p.2)) < 13 && sturdy(at(0, -1, 0), 1)
        }
        "sugar_cane" => {
            bn == "sugar_cane" || matches!(bn, "grass_block" | "dirt" | "coarse_dirt" | "podzol" | "sand" | "red_sand") && SIDES.iter().any(|&(dx, dz)| water(at(dx, -1, dz)))
        }
        "cactus" => {
            SIDES.iter().all(|&(dx, dz)| {
                let r = at(dx, 0, dz);
                let row = crate::block::row(r >> 4);
                !(row.solid && row.blocks_move) && !matches!(r >> 4, 10 | 11)
            }) && matches!(bn, "cactus" | "sand" | "red_sand")
                && !matches!(at(0, 1, 0) >> 4, 8..=11)
        }
        "lily_pad" => false,
        "vine" => SIDES.iter().any(|&(dx, dz)| full(at(dx, 0, dz))) || full(at(0, 1, 0)),
        "chorus_plant" => matches!(bn, "chorus_plant" | "end_stone"),
        "chorus_flower" => {
            if matches!(bn, "chorus_plant" | "end_stone") {
                true
            } else if bn != "air" {
                false
            } else {
                let mut plants = 0;
                for &(dx, dz) in &SIDES {
                    match name_of(at(dx, 0, dz)) {
                        "chorus_plant" => plants += 1,
                        "air" => {}
                        _ => return Some(false),
                    }
                }
                plants == 1
            }
        }
        "seagrass" | "kelp" => water_src(at(0, 0, 0)),
        _ => return None,
    })
}

/// 면이 꽉 찬 블록 (덩굴 받침 — 정품 isFaceSturdy 근사: 새 블록은 모양 표 위·아래 면 둘 다, 옛 블록은 opaque_cube)
fn full(raw: u16) -> bool {
    if raw >> 4 == 0 {
        return false;
    }
    if super::st(raw).is_some() {
        return sturdy(raw, 1) && sturdy(raw, -1);
    }
    crate::block::row(raw >> 4).opaque_cube
}

/// /setblock (ef BlockInput.a(aag, fx, int) place → buo.b updateFromNeighbourShapes): 덤불류는 공기가 되지만 `if (state.isAir())
/// state = 원래 상태` 라 그대로 놓이고 (다음 이웃 변화 때 부서짐), 대나무·덩굴은 updateShape 가 건 1틱 예약이 남는다 (S1·S3 정품 대조).
/// (놓을 raw, 예약할까)
pub fn setblock(srv: &Server, p: Pos, raw: u16) -> (u16, bool) {
    (raw, matches!(check(srv, p, raw), Some((false, true))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 새_블록_부서짐_효과_번호() {
        // 1.8 2001 data = id | meta << 12 → 1.16 상태 번호 (전에는 id > 255 면 0 = 공기)
        let b = super::super::block("sweet_berry_bush").expect("열매 덤불");
        let data = b.id as i32;
        let s = crate::v1165::tables::state16_of_12(data);
        assert_ne!(s, 0);
        assert_eq!(s, super::super::state16(b.id << 4));
    }

    #[test]
    fn 대나무_받침_태그는_정품_9개() {
        assert_eq!(BAMBOO_ON.len(), 9);
        assert!(!BAMBOO_ON.contains(&"bedrock"));
    }
}
