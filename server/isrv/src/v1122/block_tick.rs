//! 1.12 블록의 틱·이웃 규칙 (1.12.2 서버 세계에만 있는 번호라 다른 버전에선 불리지 않는다).
//! 바깥(tick::update · randtick)의 블록 번호 갈래는 여기 한 줄씩만 부른다.
//!
//! | 블록 | 정품 | 언제 |
//! |---|---|---|
//! | 비트 207 | aov.b | 무작위 틱 |
//! | 마그마 213 | arw.b | 무작위 틱 |
//! | 콘크리트 가루 252 | apq.c · apq.a · apq.e | 놓임·이웃 바뀜 |
//! | 흙길 208 | arc.a → b | 이웃 바뀜 |

use super::blocks;
use crate::randtick;
use crate::server::Server;
use crate::tick;

/// aov.b: 1/3 은 받침 검사만(e), 나머지는 aps.b (최대 나이 3)
pub fn beetroot_random(srv: &mut Server, x: i32, y: i32, z: i32, state: u16) {
    if srv.mobs.rng().next_int_n(3) == 0 {
        randtick::check_and_drop(srv, x, y, z, state);
    } else {
        randtick::check_and_drop(srv, x, y, z, state);
        if randtick::light_neighbors(srv, x, y + 1, z) >= 9 && state & 3 < 3 {
            let f = randtick::growth_chance(srv, blocks::BEETROOTS, x, y, z);
            if srv.mobs.rng().next_int_n((25.0 / f) as i32 + 1) == 0 {
                tick::set_block_quiet(srv, x, y, z, (state & !3) | ((state & 3) + 1));
            }
        }
    }
}

/// arw.b: 위가 물(aox.j 9 · aox.i 8)이면 위를 공기로 + 쉭 소리 qf.bN (0.5, 2.6 + (r−r)×0.8). 입자 fj.m 은 안 보냄(미구현)
pub fn magma_random(srv: &mut Server, x: i32, y: i32, z: i32) {
    if matches!(srv.world.get(x, y + 1, z) >> 4, 8 | 9) {
        tick::set_block(srv, x, y + 1, z, 0);
        let r = srv.mobs.rng();
        let pitch = 2.6 + (r.next_float() - r.next_float()) * 0.8;
        let mut o = crate::proto::Out::id(0x29);
        o.string("block.fire.extinguish").i32(((x as f64 + 0.5) * 8.0) as i32).i32(((y as f64 + 1.5) * 8.0) as i32).i32(((z as f64 + 0.5) * 8.0) as i32).f32(0.5).u8(((pitch * 63.0) as i32).clamp(0, 255) as u8);
        srv.broadcast(o);
    }
}

/// apq.c onBlockAdded · apq.a neighborChanged: 물에 닿으면 굳고, 아니면 aqm(BlockFalling) 예약 틱 2
pub fn powder_update(srv: &mut Server, x: i32, y: i32, z: i32, state: u16) {
    if !concrete_harden(srv, x, y, z, state) {
        tick::schedule(srv, x, y, z, blocks::CONCRETE_POWDER, 2);
    }
}

/// arc.a → b: 위 칸 재질이 단단하면(isSolid) 흙으로
pub fn grass_path_neighbor(srv: &mut Server, x: i32, y: i32, z: i32) {
    if crate::block::row(srv.world.get(x, y + 1, z) >> 4).solid {
        tick::set_block(srv, x, y, z, 3 << 4);
    }
}

/// apq.e: 아래를 뺀 다섯 면 중 물 재질(bcz.h)이 있으면 같은 색 콘크리트(aox.dR 251)로 (flag 3)
pub fn concrete_harden(srv: &mut Server, x: i32, y: i32, z: i32, state: u16) -> bool {
    let wet = [(0, 1, 0), (0, 0, -1), (0, 0, 1), (-1, 0, 0), (1, 0, 0)].iter().any(|(dx, dy, dz)| matches!(srv.world.get(x + dx, y + dy, z + dz) >> 4, 8 | 9));
    if wet {
        tick::set_block(srv, x, y, z, (blocks::CONCRETE << 4) | (state & 15));
    }
    wet
}
