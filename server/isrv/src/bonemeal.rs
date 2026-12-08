//! 뼛가루 (정품 ze.a(zx, adm, cj) applyBonemeal + afj IGrowable 8 블록).
//! ze.a: 블록이 afj 이고 a(…, isClient) canGrow 면 (서버) a(adm, Random, cj, alz) canUseBonemeal 일 때 b() grow,
//! 그리고 성공·실패와 상관없이 한 개 줄고 참 — 참이면 부르는 쪽이 S28 2005(초록 입자) 를 보낸다.
//! 난수는 모두 세계 난수(adm.s) — isrv 는 세계 난수(몹 JRand) 를 쓴다.

use crate::server::Server;
use crate::tick;
use isrv_worldgen::rand::JavaRandom;

/// ns.a(Random, 2, 5) = nextInt(4) + 2
fn rand_2_5(srv: &mut Server) -> u16 {
    srv.mobs.rng().next_int_n(4) as u16 + 2
}

/// afj.a(adm, cj, alz, boolean) canGrow
fn can_grow(srv: &Server, x: i32, y: i32, z: i32, state: u16) -> bool {
    let meta = state & 15;
    match state >> 4 {
        // afz: 나이 < 7
        59 | 141 | 142 => meta < 7,
        // ajx: 나이 != 7
        104 | 105 => meta != 7,
        // afu: 나이(bit 2..3) < 2
        127 => (meta >> 2) < 2,
        // akc: 마른 덤불(0) 이 아님
        31 => meta != 0,
        // agi: 큰 풀(2)·큰 고사리(3) 가 아님 (위 반쪽이면 아래 반쪽 종류)
        175 => {
            let v = double_plant_variant(srv, x, y, z, state);
            v != 2 && v != 3
        }
        // ajj 묘목 · aia 버섯 · ahe 잔디
        6 | 39 | 40 | 2 => true,
        _ => false,
    }
}

/// agi.e(adq, cj) getVariant
fn double_plant_variant(srv: &Server, x: i32, y: i32, z: i32, state: u16) -> u16 {
    if state & 8 != 0 {
        let below = srv.world.get(x, y - 1, z);
        if below >> 4 == 175 {
            return below & 7;
        }
        return 0;
    }
    state & 7
}

/// ze.a(zx, adm, cj): 쓰였으면 참 (부르는 쪽이 아이템을 줄이고 2005)
pub fn apply(srv: &mut Server, x: i32, y: i32, z: i32) -> bool {
    let state = srv.world.get(x, y, z);
    if !can_grow(srv, x, y, z, state) {
        return false;
    }
    let meta = state & 15;
    match state >> 4 {
        59 | 141 | 142 => {
            // afz.g: min(7, 나이 + 2..5), flag 2
            let n = (meta + rand_2_5(srv)).min(7);
            tick::set_block_quiet(srv, x, y, z, (state & !15) | n);
        }
        104 | 105 => {
            let n = (meta + rand_2_5(srv)).min(7);
            tick::set_block_quiet(srv, x, y, z, (state & !15) | n);
        }
        127 => {
            let age = (meta >> 2) + 1;
            tick::set_block_quiet(srv, x, y, z, (state & !15) | (meta & 3) | (age << 2));
        }
        31 => {
            // akc.b: 풀(1) → 큰 풀(2), 고사리(2) → 큰 고사리(3). afi.cF.d canPlaceBlockAt 이면 아래·위 flag 2
            let v = if meta == 2 { 3 } else { 2 };
            if double_plant_can_place(srv, x, y, z) {
                tick::set_block_quiet(srv, x, y, z, (175 << 4) | v);
                tick::set_block_quiet(srv, x, y + 1, z, (175 << 4) | 8);
            }
        }
        175 => {
            // agi.b: 그 꽃 한 송이를 떨굼 (afh.a spawnAsEntity — 흩어짐)
            let v = double_plant_variant(srv, x, y, z, state);
            if srv.level.rule_bool("doTileDrops") {
                crate::entity::spawn_item(srv, x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.5, crate::proto::Item::new(175, 1, v as i16), true);
            }
        }
        6 => {
            // ajj.a(…Random…): nextFloat < 0.45 이면 d (단계 → 나무)
            if (srv.mobs.rng().next_float() as f64) < 0.45 {
                crate::sapling::grow(srv, x, y, z, state);
            }
        }
        39 | 40 => {
            if (srv.mobs.rng().next_float() as f64) < 0.4 {
                big_mushroom(srv, x, y, z, state);
            }
        }
        2 => grass(srv, x, y, z),
        _ => {}
    }
    true
}

/// agi 의 afm.d canPlaceBlockAt: 그 칸 재질이 바꿀 수 있고 받침(잔디·흙·경작지) && 위가 공기
fn double_plant_can_place(srv: &Server, x: i32, y: i32, z: i32) -> bool {
    let here = srv.world.get(x, y, z) >> 4;
    let below = srv.world.get(x, y - 1, z) >> 4;
    crate::block::replaceable(here) && matches!(below, 2 | 3 | 60) && y + 1 < 256 && srv.world.get(x, y + 1, z) >> 4 == 0
}

/// aia.d generateBigMushroom: 공기로(flag 3) → aoz 큰 버섯, 실패하면 되돌림(flag 3)
fn big_mushroom(srv: &mut Server, x: i32, y: i32, z: i32, state: u16) {
    tick::set_block(srv, x, y, z, 0);
    let mut r = JavaRandom::from_raw_state(srv.mobs.rng().raw_state());
    let ok = {
        let mut a = crate::sapling::access(srv, true);
        isrv_worldgen::feature::big_mushroom(&mut a, &mut r, x, y, z, state >> 4 == 39)
    };
    srv.mobs.rng().set_raw_state(r.raw_state());
    if !ok {
        tick::set_block(srv, x, y, z, state);
    }
}

/// ahe.b grow: 위 칸에서 128 번 걷기 — 1/8 꽃(바이옴 ady.a), 나머지 풀(akc GRASS)
fn grass(srv: &mut Server, x: i32, y: i32, z: i32) {
    let t = crate::mob::blocks::table();
    let (ux, uy, uz) = (x, y + 1, z);
    'walk: for i in 0..128 {
        let (mut px, mut py, mut pz) = (ux, uy, uz);
        for _ in 0..i / 16 {
            let r = srv.mobs.rng();
            let dx = r.next_int_n(3) - 1;
            let dy = (r.next_int_n(3) - 1) * r.next_int_n(3) / 2;
            let dz = r.next_int_n(3) - 1;
            px += dx;
            py += dy;
            pz += dz;
            if srv.world.get(px, py - 1, pz) >> 4 != 2 || t.info(srv.world.get(px, py, pz)).normal {
                continue 'walk;
            }
        }
        if crate::randtick::mat(srv.world.get(px, py, pz)) == b'a' {
            if srv.mobs.rng().next_int_n(8) == 0 {
                let biome = crate::randtick::biome_at(srv, px, pz);
                let mut r = JavaRandom::from_raw_state(srv.mobs.rng().raw_state());
                let st = isrv_worldgen::populate::pick_flower(biome, &mut r, px, pz);
                srv.mobs.rng().set_raw_state(r.raw_state());
                if (0..256).contains(&py) && crate::randtick::can_stay(srv, px, py, pz, st) {
                    tick::set_block(srv, px, py, pz, st);
                }
            } else {
                let st = (31 << 4) | 1;
                if (0..256).contains(&py) && crate::randtick::can_stay(srv, px, py, pz, st) {
                    tick::set_block(srv, px, py, pz, st);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crops_grow_2_to_5_and_cap_at_7() {
        let mut s = crate::randtick::tests::overworld("bm-crop");
        crate::tick::set_block_quiet(&mut s, 0, 3, 0, 60 << 4);
        crate::tick::set_block_quiet(&mut s, 0, 4, 0, 59 << 4);
        assert!(apply(&mut s, 0, 4, 0));
        let a = s.world.get(0, 4, 0) & 15;
        assert!((2..=5).contains(&a), "나이 {a}");
        while s.world.get(0, 4, 0) & 15 < 7 {
            assert!(apply(&mut s, 0, 4, 0));
        }
        assert_eq!(s.world.get(0, 4, 0) & 15, 7);
        assert!(!apply(&mut s, 0, 4, 0), "다 자란 밀엔 안 쓰임");
    }

    #[test]
    fn tallgrass_becomes_double_and_grass_spreads_plants() {
        let mut s = crate::randtick::tests::overworld("bm-grass");
        crate::tick::set_block_quiet(&mut s, 0, 4, 0, (31 << 4) | 1);
        assert!(apply(&mut s, 0, 4, 0));
        assert_eq!(s.world.get(0, 4, 0), (175 << 4) | 2);
        assert_eq!(s.world.get(0, 5, 0), (175 << 4) | 8);
        assert!(!apply(&mut s, 0, 4, 0), "큰 풀엔 안 쓰임");
        // 잔디 블록: 둘레에 풀·꽃이 생김
        assert!(apply(&mut s, 8, 3, 8));
        let n = (-7..=7).flat_map(|dx| (-7..=7).map(move |dz| (dx, dz))).filter(|&(dx, dz)| matches!(s.world.get(8 + dx, 4, 8 + dz) >> 4, 31 | 37 | 38)).count();
        assert!(n >= 8, "풀·꽃 {n}");
        assert!(!apply(&mut s, 0, 2, 0), "흙엔 안 쓰임");
    }

    #[test]
    fn dead_bush_and_stone_refuse() {
        let mut s = crate::randtick::tests::overworld("bm-no");
        crate::tick::set_block_quiet(&mut s, 0, 4, 0, 31 << 4);
        assert!(!apply(&mut s, 0, 4, 0));
        crate::tick::set_block_quiet(&mut s, 0, 4, 0, 1 << 4);
        assert!(!apply(&mut s, 0, 4, 0));
    }
}
