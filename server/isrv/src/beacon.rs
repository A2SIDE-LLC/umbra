//! 신호기 (aff BlockBeacon · akv TileEntityBeacon) — rs-boss 레인.
//!
//! 정품 대조:
//! - `akv.c()`: 세계 시간 % 80 == 0 마다 `m()` = `B()`(피라미드·광선) + `A()`(효과).
//! - `B()`: 위로 255 까지 훑어 유리(20)·색 유리(95)는 통과, 빛 감쇠 15 이상이고 기반암이 아닌 블록이 있으면
//!   광선 꺼짐. 피라미드 1~4단: y−n 의 (2n+1)² 칸이 전부 철(42)·금(41)·다이아(57)·에메랄드(133) 블록.
//! - `A()`: 광선이 켜지고 단수 > 0, 1차 효과 > 0 이면 범위 = 10 + 10×단. 단 4 에서 1차 = 2차면
//!   증폭 1, 아니면 0. 지속 180틱, ambient·particles true. 단 4 에서 1차 ≠ 2차이고 2차 > 0 이면
//!   2차를 증폭 0 으로 함께.
//! - `akv.h(int)`: 1 이동·3 성급함·11 저항·8 점프 강화·5 힘만 허용.
//! - `akv.b(int,int)`: 저장 `Levels`·`Primary`·`Secondary`, 결제 칸은 다이아(264)·철(265)·금(266)·에메랄드(388).
//! - C17 `MC|Beacon`: 창이 비컨이고 결제 칸이 비어 있지 않으면 1개 소모하고 1·2차 효과를 바꾼다 (`lm`).
//! - 창 `xl` ContainerBeacon: 칸 0 결제 + 플레이어 36칸, gui `minecraft:beacon`, 진행값 0 Levels·1 Primary·2 Secondary.
//!
//! 정품과 다른 점:
//! - 광선 색 층 목록(`akv.f`)은 클라 몫이라 만들지 않는다 (차단 판정만 한다).
//! - 효과 상자 y 범위는 정품 `offset(0, getActualHeight(), 0)` 의 결과(비컨 y−범위 위쪽 전부)를 그대로 쓴다.
//! - 업적(비컨 설치)은 없다.

use crate::container::tiles;
use crate::proto::Buf;
use crate::server::Server;

const BEACON: u16 = 138;
const PAY: [i16; 4] = [264, 265, 266, 388];

/// akv.h(int): 허용 효과만 (1 이동·3 성급함·11 저항·8 점프 강화·5 힘·10 재생)
fn effect_id(id: i32) -> i32 {
    if matches!(id, 1 | 3 | 11 | 8 | 5 | 10) {
        id
    } else {
        0
    }
}

/// akv.B(): (단수, 광선 켜짐)
fn pyramid(srv: &Server, p: (i32, i32, i32)) -> (i32, bool) {
    let (x, y, z) = p;
    // 광선: 위로 훑는다
    let mut beam = true;
    for yy in y + 1..256 {
        let id = srv.world.get(x, yy, z) >> 4;
        if id == 20 || id == 95 {
            continue;
        }
        if crate::block::row(id).opacity >= 15 && id != 7 {
            beam = false;
            break;
        }
    }
    let mut levels = 0;
    if beam {
        for n in 1..=4 {
            let yy = y - n;
            if yy < 0 {
                break;
            }
            let mut ok = true;
            'ring: for xx in x - n..=x + n {
                for zz in z - n..=z + n {
                    let id = srv.world.get(xx, yy, zz) >> 4;
                    if !matches!(id, 42 | 41 | 57 | 133) {
                        ok = false;
                        break 'ring;
                    }
                }
            }
            if !ok {
                break;
            }
            levels = n;
        }
    }
    (levels, beam)
}

/// akv.A(): 범위 안 플레이어에게 효과
fn apply_effects(srv: &mut Server, p: (i32, i32, i32), levels: i32, primary: i32, secondary: i32) {
    if levels <= 0 || primary <= 0 {
        return;
    }
    let range = levels * 10 + 10;
    let amp = if levels >= 4 && primary == secondary { 1 } else { 0 };
    let (x, y, z) = p;
    for i in 0..srv.players.len() {
        if !srv.players[i].joined || srv.players[i].dead {
            continue;
        }
        let pl = &srv.players[i];
        let inside = pl.x >= x as f64 - range as f64
            && pl.x <= x as f64 + 1.0 + range as f64
            && pl.z >= z as f64 - range as f64
            && pl.z <= z as f64 + 1.0 + range as f64
            && pl.y >= y as f64 - range as f64
            && pl.y <= 256.0;
        if !inside {
            continue;
        }
        crate::potion::add(srv, i, crate::potion::Effect { id: primary, amp, dur: 180, ambient: true, particles: true });
        if levels >= 4 && primary != secondary && secondary > 0 {
            crate::potion::add(srv, i, crate::potion::Effect { id: secondary, amp: 0, dur: 180, ambient: true, particles: true });
        }
    }
}

/// akv.c(): 80틱마다 피라미드를 다시 보고 효과를 준다
pub fn tick(srv: &mut Server, p: (i32, i32, i32)) {
    if srv.world.get(p.0, p.1, p.2) >> 4 != BEACON {
        return;
    }
    if srv.world.time % 80 != 0 {
        return;
    }
    let Some((old, primary, secondary)) = tiles::with(|t| t.map.get(&p).map(|x| (x.levels, x.primary, x.secondary))) else { return };
    let (levels, beam) = pyramid(srv, p);
    // ---- isrv12b ---- avh.E? 1.12: 80틱마다 둘레 상자(10·5) 안 oq 에 m.? construct_beacon(층 수)
    if crate::v1122::blocks::on() && levels > 0 {
        let (x, y, z) = (p.0 as f64, p.1 as f64, p.2 as f64);
        crate::v1122::advance::queue(crate::v1122::advance::Who::Box((x - 10.0, y - 4.0 - 5.0, z - 10.0), (x + 10.0, y + 5.0, z + 10.0)), crate::v1122::advance::Ev::Beacon(levels as i32));
    }
    // akv.m 끝: j == 4 && 이전 < j 이면 aug(x, y, z, x, y − 4, z) + (10, 5, 10) 안 플레이어 모두 fullBeacon
    if levels == 4 && old < levels {
        let (x, y, z) = (p.0 as f64, p.1 as f64, p.2 as f64);
        let bb = crate::mob::phys::Aabb::new(x - 10.0, y - 4.0 - 5.0, z - 10.0, x + 10.0, y + 5.0, z + 10.0);
        crate::achievement::trigger_in_box(srv, &bb, "fullBeacon");
    }
    let changed = tiles::with(|t| {
        t.map.get_mut(&p).map(|x| {
            let c = x.levels != levels;
            x.levels = levels;
            if c {
                x.dirty = true;
            }
            c
        })
    });
    let _ = changed;
    if beam {
        apply_effects(srv, p, levels, primary, secondary);
    }
}

/// lm C17 "MC|Beacon": 결제 칸을 1개 쓰고 1·2차 효과를 바꾼다
pub fn on_plugin(srv: &mut Server, i: usize, data: &[u8]) {
    let Some(p) = crate::container::open_kind_pos(srv, i, crate::container::Kind::Beacon) else { return };
    let mut b = Buf::new(data);
    let (Ok(primary), Ok(secondary)) = (b.i32(), b.i32()) else { return };
    let Some(it) = tiles::get(p, 0) else { return };
    if !PAY.contains(&it.id) {
        return;
    }
    let mut rest = it;
    rest.count -= 1;
    tiles::set(p, 0, if rest.count > 0 { Some(rest) } else { None });
    let (p1, p2) = (effect_id(primary), effect_id(secondary));
    tiles::with(|t| {
        if let Some(x) = t.map.get_mut(&p) {
            x.primary = p1;
            x.secondary = p2;
            x.dirty = true;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn beacon_regeneration_secondary_power() {
        assert_eq!(effect_id(10), 10, "Regeneration (10) must be allowed");
        assert_eq!(effect_id(1), 1);
        assert_eq!(effect_id(99), 0);

        let mut srv = crate::server::test_server("beacon-regen", 2);
        let (conn, _rx) = crate::conn::Conn::test();
        let mut p = crate::player::Player::new(1, "p1".into(), 1, conn);
        p.joined = true;
        p.x = 0.5;
        p.y = 5.0;
        p.z = 0.5;
        srv.players.push(p);

        apply_effects(&mut srv, (0, 5, 0), 4, 1, 10);
        assert!(crate::potion::has(&srv, 0, 1), "primary Speed applied");
        assert!(crate::potion::has(&srv, 0, 10), "secondary Regeneration applied at Tier 4");
    }
}
