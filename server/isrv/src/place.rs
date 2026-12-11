//! 블록 놓기 상태 (정품 afh.a(adm, cj, cq, float, float, float, int, pr) onBlockPlaced + 각 블록 class 의 메타 규칙,
//! yo ItemBlock / zb ItemDoor / aax ItemSlab / aak ItemReed …). 결과는 놓을 (state) 와 덧붙일 칸.

use crate::block;
use crate::v1122::blocks as b12;

/// EnumFacing 숫자 (cq): 0 아래 1 위 2 북 3 남 4 서 5 동
pub const DOWN: u8 = 0;
pub const UP: u8 = 1;

pub fn face_offset(face: u8) -> (i32, i32, i32) {
    match face {
        0 => (0, -1, 0),
        1 => (0, 1, 0),
        2 => (0, 0, -1),
        3 => (0, 0, 1),
        4 => (-1, 0, 0),
        _ => (1, 0, 0),
    }
}

/// cq.a(double yaw) fromAngle → 수평 방향 cq 숫자 (2 북 3 남 4 서 5 동). MathHelper.floor(yaw*4/360 + 0.5) & 3 : 0 남 1 서 2 북 3 동
pub fn player_facing(yaw: f32) -> u8 {
    match ((yaw as f64 * 4.0 / 360.0 + 0.5).floor() as i32) & 3 {
        0 => 3,
        1 => 4,
        2 => 2,
        _ => 5,
    }
}

pub fn opposite(f: u8) -> u8 {
    match f {
        0 => 1,
        1 => 0,
        2 => 3,
        3 => 2,
        4 => 5,
        _ => 4,
    }
}

/// cq.b() getHorizontalIndex: 남 0 서 1 북 2 동 3
pub fn horizontal_index(f: u8) -> u16 {
    match f {
        3 => 0,
        4 => 1,
        2 => 2,
        _ => 3,
    }
}

/// cq.e() rotateY (시계방향): 북→동→남→서
pub fn rotate_y(f: u8) -> u8 {
    match f {
        2 => 5,
        5 => 3,
        3 => 4,
        _ => 2,
    }
}

// ---- isrv12 ---- 203 보라 계단 (aud — 1.8.9 계단 규칙과 같은 getStateForPlacement), 205/204 보라 반블록 (asz)
const STAIRS: &[u16] = &[53, 67, 108, 109, 114, 128, 134, 135, 136, 156, 163, 164, 180, 203];
pub const SLABS: &[(u16, u16)] = &[(44, 43), (126, 125), (182, 181), (205, 204)];

/// 아이템 → 놓는 블록 (ItemBlock 이 아닌 aak ItemReed 류 + 문 + 표지판 …)
pub fn item_block(item: i16) -> Option<u16> {
    Some(match item {
        323 => 63,
        324 => 64,
        330 => 71,
        427 => 193,
        428 => 194,
        429 => 195,
        430 => 196,
        431 => 197,
        331 => 55,
        338 => 83,
        354 => 92,
        355 => 26,
        356 => 93,
        404 => 149,
        379 => 117,
        380 => 118,
        390 => 140,
        397 => 144,
        // ---- fin1165 ---- ItemBanner(aak): 서 있는 현수막 176 / 벽 177 (아래 placement 에서 고름)
        425 => 176,
        295 => 59,
        391 => 141,
        392 => 142,
        372 => 115,
        361 => 104,
        362 => 105,
        326 => 8,
        // zy.F string = aar(ItemReed, 철사)
        287 => 132,
        327 => 10,
        // ---- isrv12 ---- 1.12 비트 씨앗 (1.12.2 서버에만 있는 아이템이라 번호 겹침 없음)
        435 if crate::v1122::item::on() => crate::v1122::blocks::BEETROOTS,
        _ => {
            let r = block::item(item as i32)?;
            if r.block < 0 {
                return None;
            }
            r.block as u16
        }
    })
}

pub struct Placement {
    pub state: u16,
    /// 문·침대의 다른 반쪽 (dx, dy, dz, state)
    pub extra: Option<(i32, i32, i32, u16)>,
    /// 놓을 자리를 바꿈 (반 블록 합치기: 클릭한 칸 자체를 바꿈)
    pub at_clicked: bool,
}

/// 놓을 상태. clicked_state = 클릭한 칸, face = 클릭 면, cursor = 면 위 0..1 (C08 의 /16 값),
/// below_solid = 놓는 자리 아래가 단단한지 (식물·횃불 판정용)
pub fn placement(item: i16, damage: i16, clicked_state: u16, face: u8, cursor: (f32, f32, f32), yaw: f32) -> Option<Placement> {
    // ---- isflat ---- 1.16.5 모드 새 아이템 (속성 규칙은 놓은 뒤 flat::place::after)
    if let Some(p) = crate::flat::place::placement(item, clicked_state, face, cursor) {
        return Some(p);
    }
    let id = item_block(item)?;
    // ---- mods v5 2단계 ---- v5 블록 아이템: 등록 데이터의 놓기 규칙(fixed·facing4·half·facing4_half)으로 meta
    if let Some(d) = crate::v5::block::def(id) {
        let meta = if matches!(d.place, crate::v5::block::Place::Damage) { (damage as u16 & 15).min(d.states.saturating_sub(1) as u16) } else { d.place.meta(face, cursor.1, yaw) as u16 };
        return Some(Placement { state: (id << 4) | meta, extra: None, at_clicked: false });
    }
    // ---- isrv12 ---- 1.12 블록 (198..=255) 놓기 규칙
    if let Some(p) = crate::v1122::blocks::placement(id, damage, clicked_state, face, player_facing(yaw)) {
        return p;
    }
    let dmg = damage as u16 & 15;
    let sub = block::item(item as i32).map(|r| r.max_damage == 0).unwrap_or(false);
    let base_meta = |m: u16| -> u16 { (id << 4) | (m & 15) };
    let pf = player_facing(yaw);
    let top_half = face == DOWN || (face != UP && cursor.1 > 0.5);
    let mut p = Placement { state: base_meta(if sub && block::item(item as i32).map(|r| r.block >= 0).unwrap_or(false) { dmg } else { 0 }), extra: None, at_clicked: false };
    match id {
        // ---- fin1165 ---- 잎: ItemLeaves.getMetadata(d) = d | 4 (붙인 잎은 썩지 않음 — 1.16 LeavesBlock.getStateForPlacement persistent=true)
        18 | 161 => {
            p.state = (id << 4) | (dmg & 3) | 4;
        }
        // 반 블록: 같은 종류 아래쪽 반 위를 누르면 겹 반 블록 (aax.a)
        _ if SLABS.iter().any(|s| s.0 == id) => {
            let (_, double) = *SLABS.iter().find(|s| s.0 == id).unwrap();
            let kind = dmg & 7;
            if clicked_state >> 4 == id && (clicked_state & 7) == kind {
                let is_top = clicked_state & 8 != 0;
                if (face == UP && !is_top) || (face == DOWN && is_top) {
                    p.state = (double << 4) | kind;
                    p.at_clicked = true;
                    return Some(p);
                }
            }
            p.state = (id << 4) | kind | if top_half { 8 } else { 0 };
        }
        _ if STAIRS.contains(&id) => {
            // ahu.a: FACING = 플레이어 방향, HALF = 아래면/윗쪽 클릭이면 TOP. meta = 5 - facing.index | top<<2
            let m = (5 - pf as u16) | if top_half { 4 } else { 0 };
            p.state = (id << 4) | m;
        }
        // 통나무: 축 = 클릭 면 축 (ahp.a) — y 0, x 4, z 8
        17 | 162 => {
            let axis = match face {
                0 | 1 => 0,
                4 | 5 => 4,
                _ => 8,
            };
            p.state = (id << 4) | (dmg & 3) | axis;
        }
        // 횃불류: 클릭 면 쪽으로 (아래 면은 못 붙임). meta 1 동 2 서 3 남 4 북 5 위
        50 | 75 | 76 => {
            let m = match face {
                1 => 5,
                2 => 4,
                3 => 3,
                4 => 2,
                5 => 1,
                _ => return None,
            };
            p.state = (id << 4) | m;
        }
        // 정면이 플레이어를 보는 블록 (상자·화로·디스펜서·드로퍼·호박·잭오랜턴·엔더상자): opposite(플레이어 방향)
        54 | 146 | 61 | 62 | 130 => p.state = (id << 4) | opposite(pf) as u16,
        23 | 158 => {
            // 디스펜서/드로퍼: 위아래도 (BlockPistonBase.getFacingFromEntity 방식은 생략, 수평만)
            p.state = (id << 4) | opposite(pf) as u16;
        }
        // 120 엔드 포탈 틀 (BlockEndPortalFrame.onBlockPlacedBy: 플레이어 방향 반대, 눈 없음)
        86 | 91 | 120 => p.state = (id << 4) | horizontal_index(opposite(pf)),
        // 철사 덫 갈고리 (akj.a onBlockPlaced / b canPlaceBlockOnSide): 수평 면에만, FACING = 클릭 면, meta = horizontalIndex
        131 => {
            if face < 2 {
                return None;
            }
            p.state = (131 << 4) | horizontal_index(face);
        }
        // 사다리: 클릭한 수평 면
        65 => {
            if face < 2 {
                return None;
            }
            p.state = (id << 4) | face as u16;
        }
        // 문 (zb.a): 위 면에만, 아래 메타 = facing.rotateY().horizontalIndex, 위 = 8 | 경첩
        64 | 71 | 193..=197 => {
            if face != UP {
                return None;
            }
            let lower = horizontal_index(rotate_y(pf));
            p.state = (id << 4) | lower;
            p.extra = Some((0, 1, 0, (id << 4) | 8));
        }
        // ---- fin1165 ---- 이층 식물 (aga BlockDoublePlant.onBlockPlacedBy: 위 칸 = 8 · canPlaceBlockAt 이 위 칸 빈 것도 봄 — use_block 의 extra 검사)
        // 전에는 아래 칸만 놓여 해바라기·라일락·장미 덤불·모란·큰 잔디·큰 고사리 위 반쪽이 없었다 (정품 1.16 서버 전수 대조 p3)
        175 => {
            p.extra = Some((0, 1, 0, (175 << 4) | 8));
        }
        // 표지판: 위 면이면 서 있는 것(63, 회전 16방향), 옆 면이면 벽 표지판(68, 면)
        63 => {
            if face == DOWN {
                return None;
            }
            if face == UP {
                let rot = (((yaw + 180.0) * 16.0 / 360.0 + 0.5).floor() as i32 & 15) as u16;
                p.state = (63 << 4) | rot;
            } else {
                p.state = (68 << 4) | face as u16;
            }
        }
        // 머리(해골): 위 면이면 바닥(1, 회전은 타일 Rot), 옆 면이면 벽(2..5). SkullType 은 타일 (aat ItemSkull)
        144 => {
            if face == DOWN {
                return None;
            }
            p.state = (144 << 4) | if face == UP { 1 } else { face as u16 };
        }
        // ---- fin1165 ---- 현수막 (aak ItemBanner.onItemUse): 아래 면 실패, 위 면 = 서 있는 것(176, 회전 floor((yaw+180)·16/360 + 0.5) & 15),
        // 옆 면 = 벽(177, 면). 바탕색·무늬는 타일 (use_block banner_placed). 전에는 아이템→블록 짝이 없어 놓이지 않았다 (정품 전수 대조)
        176 => {
            if face == DOWN {
                return None;
            }
            p.state = if face == UP { (176 << 4) | ((((yaw + 180.0) * 16.0 / 360.0 + 0.5).floor() as i32) & 15) as u16 } else { (177 << 4) | face as u16 };
        }
        // 침대: 발쪽 = 놓는 칸, 머리 = 플레이어 방향으로 한 칸 (ze ItemBed). meta = horizontalIndex, 머리 | 8
        26 => {
            if face != UP {
                return None;
            }
            let hi = horizontal_index(pf);
            let (dx, _, dz) = face_offset(pf);
            p.state = (26 << 4) | hi;
            p.extra = Some((dx, 0, dz, (26 << 4) | hi | 8));
        }
        // 레버·버튼: 면 방향 (aih / afl). 버튼 meta 1 동 2 서 3 남 4 북 5 위 0 아래
        69 => {
            let m = match face {
                0 => 7 - if matches!(pf, 4 | 5) { 7 } else { 0 },
                1 => 5 + if matches!(pf, 4 | 5) { 1 } else { 0 },
                2 => 4,
                3 => 3,
                4 => 2,
                _ => 1,
            };
            p.state = (69 << 4) | m;
        }
        77 | 143 => {
            let m = match face {
                0 => 0,
                1 => 5,
                2 => 4,
                3 => 3,
                4 => 2,
                _ => 1,
            };
            p.state = (id << 4) | m;
        }
        // 다락문: 면 + 위쪽 반 (ajm). meta: 0 북쪽에 붙음… = 반대 면 → 1 남 2 동 3 서 순서 (BlockTrapDoor.getMetaForFacing)
        96 | 167 => {
            let f = if face < 2 { opposite(pf) } else { face };
            let m = match f {
                2 => 0,
                3 => 1,
                4 => 2,
                _ => 3,
            };
            p.state = (id << 4) | m | if top_half && face != UP || face == DOWN { 8 } else { 0 };
        }
        // 울타리 문: 플레이어 방향 horizontalIndex (agt)
        107 | 183..=187 => p.state = (id << 4) | horizontal_index(pf),
        // 중계기·비교기: 플레이어 방향의 반대가 출력… meta = horizontalIndex(opposite?) — ahq: FACING = placer.getHorizontalFacing().getOpposite()
        93 | 149 => p.state = (id << 4) | horizontal_index(opposite(pf)),
        // 피스톤: 위/아래 보기 포함은 생략, 수평만 (BlockPistonBase.getFacingFromEntity)
        29 | 33 => p.state = (id << 4) | opposite(pf) as u16,
        // 호퍼: 클릭 면 반대 (아래면 아래로)
        154 => {
            let f = opposite(face);
            p.state = (154 << 4) | if f == UP { 0 } else { f as u16 };
        }
        // 양털·색유리 등 하위 종류는 기본 규칙(손상값). 물/용암 양동이는 흐르는 원천 (meta 0)
        8 | 10 => p.state = id << 4,
        _ => {}
    }
    Some(p)
}

/// 블록이 서 있으려면 아래(또는 붙은 면)가 받쳐 줘야 하는가 → 받침 칸 상대 좌표
pub fn support(state: u16) -> Option<(i32, i32, i32)> {
    let id = state >> 4;
    let m = state & 15;
    match id {
        6 | 31 | 32 | 37 | 38 | 39 | 40 | 55 | 59 | b12::BEETROOTS | 63 | 70 | 72 | 78 | 83 | 93 | 94 | 104 | 105 | 115 | 141 | 142 | 147 | 148 | 149 | 150 | 171 | 175 | 140 | 27 | 28 | 66 | 157 | 92 => Some((0, -1, 0)),
        64 | 71 | 193..=197 => Some(if m & 8 != 0 { (0, -1, 0) } else { (0, -1, 0) }),
        50 | 75 | 76 => Some(match m {
            1 => (-1, 0, 0),
            2 => (1, 0, 0),
            3 => (0, 0, -1),
            4 => (0, 0, 1),
            _ => (0, -1, 0),
        }),
        68 | 65 => Some(match m {
            2 => (0, 0, 1),
            3 => (0, 0, -1),
            4 => (1, 0, 0),
            _ => (-1, 0, 0),
        }),
        77 | 143 => Some(match m & 7 {
            0 => (0, 1, 0),
            1 => (-1, 0, 0),
            2 => (1, 0, 0),
            3 => (0, 0, -1),
            4 => (0, 0, 1),
            _ => (0, -1, 0),
        }),
        // akj.a(adm,cj,alz,afh): FACING 반대쪽 칸이 받침 (horizontalIndex 0 남 1 서 2 북 3 동)
        131 => Some(match m & 3 {
            0 => (0, 0, -1),
            1 => (1, 0, 0),
            2 => (0, 0, 1),
            _ => (-1, 0, 0),
        }),
        69 => Some(match m & 7 {
            0 | 7 => (0, 1, 0),
            1 => (-1, 0, 0),
            2 => (1, 0, 0),
            3 => (0, 0, -1),
            4 => (0, 0, 1),
            _ => (0, -1, 0),
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rules() {
        // 남쪽(yaw 0) 보며 계단 → facing 남(3) → meta 5-3 = 2
        assert_eq!(placement(53, 0, 0, UP, (0.5, 1.0, 0.5), 0.0).unwrap().state, (53 << 4) | 2);
        // 위쪽 반 클릭 → TOP
        assert_eq!(placement(53, 0, 0, 2, (0.5, 0.8, 0.0), 90.0).unwrap().state & 4, 4);
        // 통나무 옆으로
        assert_eq!(placement(17, 2, 0, 4, (0.0, 0.5, 0.5), 0.0).unwrap().state, (17 << 4) | 2 | 4);
        // 반 블록 합치기
        let p = placement(44, 3, (44 << 4) | 3, UP, (0.5, 0.5, 0.5), 0.0).unwrap();
        assert!(p.at_clicked && p.state == (43 << 4) | 3);
        // 양털 색
        assert_eq!(placement(35, 14, 0, UP, (0.5, 1.0, 0.5), 0.0).unwrap().state, (35 << 4) | 14);
        // 횃불 동쪽 면
        assert_eq!(placement(50, 0, 0, 5, (1.0, 0.5, 0.5), 0.0).unwrap().state, (50 << 4) | 1);
        // 상자는 플레이어를 본다: 남쪽 보면 북쪽(2)
        assert_eq!(placement(54, 0, 0, UP, (0.5, 1.0, 0.5), 0.0).unwrap().state, (54 << 4) | 2);
        // 문: 남쪽 보면 rotateY(남)=서 → index 1, 위 반쪽 8
        let d = placement(324, 0, 0, UP, (0.5, 1.0, 0.5), 0.0).unwrap();
        assert_eq!((d.state, d.extra), ((64 << 4) | 1, Some((0, 1, 0, (64 << 4) | 8))));
        // 철사 덫 갈고리: 클릭한 수평 면 = FACING (북 면 → index 2, 동 면 → 3), 위·아래 면은 못 붙임, 받침은 FACING 반대 칸
        assert_eq!(placement(131, 0, 0, 2, (0.5, 0.5, 0.0), 0.0).unwrap().state, (131 << 4) | 2);
        assert_eq!(placement(131, 0, 0, 5, (1.0, 0.5, 0.5), 0.0).unwrap().state, (131 << 4) | 3);
        assert!(placement(131, 0, 0, UP, (0.5, 1.0, 0.5), 0.0).is_none());
        assert_eq!(support((131 << 4) | 2), Some((0, 0, 1)));
        assert_eq!(support((131 << 4) | 3), Some((-1, 0, 0)));
        assert_eq!(player_facing(90.0), 4);
        assert_eq!(player_facing(-90.0), 5);
        assert_eq!(player_facing(180.0), 2);
    }
}
