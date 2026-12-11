//! 무작위 틱·천둥·얼음과 눈 (정품 le.h WorldServer.updateBlocks, adm.D setActivePlayerChunksAndCheckLight,
//! adm.a(int,int,amy) 동굴 소리) 와 블록별 randomTick (afh.a(adm,cj,alz,Random) → 대부분 b() updateTick).
//!
//! 고른 청크: 이 차원 플레이어마다 둘레 ±시야(lx.s() viewDistance) 청크 (정품 adm.D 의 HashSet). 정품은 HashSet 순서로 돌지만
//! 세계 Random 이 시드 없는 `new Random()` 이라 순서가 바깥에서 보이지 않는다 — isrv 는 플레이어 순서·x·z 순서로 돈다(미확인 차이 없음).
//! 적재 안 된 청크는 건너뛴다(정품은 PlayerManager 가 이미 적재해 둔 청크만 E 에 있다).
//!
//! 블록별로 옮긴 정품 클래스: ahe 잔디, aib 균사체, afz/afq/aiq 작물, ajx 줄기, aid 네더 사마귀, afu 코코아, afo 선인장,
//! aje 사탕수수, ags 경작지, afm 풀·꽃·덤불(checkAndDropBlock), agi 큰 꽃, akn 수련, aia 버섯, ahs 잎, ahp 얼음,
//! ajp/ajo 눈, aja 켜진 레드스톤 광석, aip 네더 포탈, ajw 용암, agl 흐르는 물·용암, agv 불(fire.rs).

use crate::server::Server;
use crate::tick;
use crate::v1122::blocks as b12;

// ───────── 정품에서 뽑은 표 (client-unsigned.jar 를 kb.c() 로 띄워 afh.y()/afh.s() 를 물어 본 값) ─────────

/// afh.y() tickRandomly 인 블록 id (49개)
pub const RANDOM_TICK: &[u16] = &[
    2, 6, 8, 10, 11, 18, 28, 31, 32, 37, 38, 39, 40, 50, 51, 59, 60, 70, 72, 74, 75, 76, 77, 78, 79, 80, 81, 83, 86, 90, 91, 92, 104, 105, 106, 110, 111,
    115, 127, 131, 132, 141, 142, 143, 147, 148, 161, 171, 175,
    // ---- isrv12 ---- 1.12 aov 비트·arw 마그마 (a(true) tickRandomly) — 1.12.2 서버 세계에만 있다
    // ---- fix12s-core ---- aqt 서리 얼음 (aro BlockIce 생성자 a(true))
    207, 212, 213,
    // ---- fix12s-content ---- apj 코러스 꽃 (생성자 a(true))
    200,
];

/// afh.s() useNeighborBrightness 인 블록 id
const USE_NEIGHBOR: &[u16] = &[
    6, 10, 11, 20, 26, 27, 28, 29, 31, 32, 33, 34, 36, 37, 38, 39, 40, 43, 44, 50, 51, 52, 53, 54, 55, 59, 60, 63, 64, 65, 66, 67, 68, 69, 70, 71, 72, 75, 76, 77, 78,
    81, 83, 85, 90, 92, 93, 94, 95, 96, 101, 102, 104, 105, 106, 107, 108, 109, 111, 113, 114, 115, 116, 117, 118, 119, 120, 122, 125, 126, 127, 128, 130, 131,
    132, 134, 135, 136, 138, 139, 140, 141, 142, 143, 144, 145, 146, 147, 148, 149, 150, 151, 154, 156, 157, 160, 163, 164, 165, 166, 167, 171, 175, 176, 177,
    178, 180, 181, 182, 183, 184, 185, 186, 187, 188, 189, 190, 191, 192, 193, 194, 195, 196, 197,
];

pub fn ticks_randomly(id: u16) -> bool {
    static T: std::sync::OnceLock<[bool; 256]> = std::sync::OnceLock::new();
    let t = T.get_or_init(|| {
        let mut t = [false; 256];
        for &i in RANDOM_TICK {
            t[i as usize] = true;
        }
        t
    });
    // ---- raid1165 ---- 1.16.5 확장 블록의 무작위 틱 (거북 알 cbf.b)
    if id >= crate::flat::EXT_FIRST && crate::flat::on() {
        static EGG: std::sync::OnceLock<u16> = std::sync::OnceLock::new();
        return id == *EGG.get_or_init(|| crate::flat::block("turtle_egg").map_or(0, |b| b.id));
    }
    if id >= crate::v5::block::BLOCK_FIRST {
        // ---- mods v5 3단계 ---- 정의 hooks 의 random_tick
        return crate::v5::logic::ticks_randomly(id);
    }
    (id as usize) < 256 && t[id as usize]
}

fn use_neighbor(id: u16) -> bool {
    static T: std::sync::OnceLock<[bool; 256]> = std::sync::OnceLock::new();
    let t = T.get_or_init(|| {
        let mut t = [false; 256];
        for &i in USE_NEIGHBOR {
            t[i as usize] = true;
        }
        t
    });
    (id as usize) < 256 && t[id as usize]
}

// ───────── 재질 (arm) — mob/blocks.rs 표의 재질 글자 ─────────

pub fn mat(state: u16) -> u8 {
    crate::mob::blocks::table().info(state).mat
}

/// ---- engfix ---- [`mat`] 인데 v5 모드 블록 칸을 공기로 읽지 않는다 (mob/blocks 표는 번호 256 이상을 공기로 본다).
/// 정의가 있으면 충돌 상자가 있을 때 b'e'(바위 — 막음·안 탐), 없으면 b'q'(막지 않음·안 탐). 재질 자체는 v5 에 없어 근사
pub fn mat_cell(state: u16) -> u8 {
    if state >> 4 >= crate::v5::BLOCK_MIN {
        return match crate::v5::block::def(state >> 4) {
            Some(d) if d.collision.iter().any(|c| !c.is_empty()) => b'e',
            Some(_) => b'q',
            None => b'a',
        };
    }
    mat(state)
}

/// arm.h() canBurn — 정품 jar 로 물어 본 값: 나무 d·잎 j·덩굴 l·양털 n·카펫 r·TNT u
pub fn mat_burns(m: u8) -> bool {
    matches!(m, b'd' | b'j' | b'l' | b'n' | b'r' | b'u')
}

/// arm.c() blocksMovement
pub fn mat_blocks(m: u8) -> bool {
    !matches!(m, b'a' | b'h' | b'i' | b'k' | b'l' | b'o' | b'q' | b'r' | b'y' | b'E' | b'G')
}

/// arm.d() isLiquid
pub fn mat_liquid(m: u8) -> bool {
    matches!(m, b'h' | b'i')
}

/// arm.a() isSolid
pub fn mat_solid(m: u8) -> bool {
    !matches!(m, b'a' | b'h' | b'i' | b'k' | b'l' | b'o' | b'q' | b'r' | b'y' | b'E')
}

// ───────── 빛 ─────────

/// amy.a(cj, sub) getLightSubtracted: max(하늘빛 − sub, 블록빛). 단면이 없으면 하늘 있는 차원은 15 − sub
fn light_sub(srv: &Server, x: i32, y: i32, z: i32, sub: i32) -> i32 {
    let y = y.min(255);
    if y < 0 {
        return 0;
    }
    let sky = if srv.world.dim == 0 { srv.world.light(true, x, y, z) as i32 } else { 0 };
    let s = sky - sub;
    let b = srv.world.light(false, x, y, z) as i32;
    s.max(b)
}

/// adm.k(cj) getLight — 하늘빛 뺌 없이
pub fn light(srv: &Server, x: i32, y: i32, z: i32) -> i32 {
    if y < 0 {
        return 0;
    }
    light_sub(srv, x, y, z, 0)
}

/// adm.l(cj) getLightFromNeighbors = adm.c(cj, true)
pub fn light_neighbors(srv: &Server, x: i32, y: i32, z: i32) -> i32 {
    light_c(srv, x, y, z, true)
}

fn light_c(srv: &Server, x: i32, y: i32, z: i32, check: bool) -> i32 {
    if !(-30000000..30000000).contains(&x) || !(-30000000..30000000).contains(&z) {
        return 15;
    }
    if check && use_neighbor(srv.world.get(x, y, z) >> 4) {
        // 위·동·서·남·북 (adm.java 392-396)
        let mut m = light_c(srv, x, y + 1, z, false);
        for (dx, dy, dz) in [(1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1)] {
            m = m.max(light_c(srv, x + dx, y + dy, z + dz, false));
        }
        return m;
    }
    if y < 0 {
        return 0;
    }
    light_sub(srv, x, y, z, srv.dims.here.weather.sky_sub)
}

/// adm.b(ads.b, cj) — 블록빛 (y 범위 밖은 0)
pub fn block_light(srv: &Server, x: i32, y: i32, z: i32) -> i32 {
    if !(0..256).contains(&y) {
        return 0;
    }
    srv.world.light(false, x, y, z) as i32
}

/// adm.b(ads.a, cj) — 하늘빛 (하늘 없는 차원 0)
fn sky_light(srv: &Server, x: i32, y: i32, z: i32) -> i32 {
    if !(0..256).contains(&y) {
        return if srv.world.dim == 0 { 15 } else { 0 };
    }
    if srv.world.dim != 0 {
        return 0;
    }
    srv.world.light(true, x, y, z) as i32
}

/// adm.i(cj) canSeeSky: 높이표 이상
pub fn can_see_sky(srv: &Server, x: i32, y: i32, z: i32) -> bool {
    match srv.world.chunks.get(&(x >> 4, z >> 4)) {
        Some(c) => y >= c.height[(((z & 15) << 4) | (x & 15)) as usize],
        None => false,
    }
}

/// adm.q(cj) getPrecipitationHeight = amy.h: 위에서부터 이동을 막거나 액체인 첫 칸 + 1 (정품 캐시 -999 와 같은 값을 매번 다시 잰다)
pub fn precip_height(srv: &Server, x: i32, z: i32) -> i32 {
    let Some(c) = srv.world.chunks.get(&(x >> 4, z >> 4)) else { return 0 };
    let top = c.sections.iter().rposition(|s| s.as_ref().is_some_and(|s| s.count > 0)).map(|i| i as i32 * 16).unwrap_or(0);
    let mut y = top + 15;
    while y > 0 {
        let m = mat(srv.world.get(x, y, z));
        if mat_blocks(m) || mat_liquid(m) {
            return y + 1;
        }
        y -= 1;
    }
    -1
}

/// adm.a(adq, cj) doesBlockHaveSolidTopSurface
pub fn solid_top(srv: &Server, x: i32, y: i32, z: i32) -> bool {
    let raw = srv.world.get(x, y, z);
    let info = crate::mob::blocks::table().info(raw);
    if info.mopaque && info.full {
        return true;
    }
    let m = raw & 15;
    match raw >> 4 {
        53 | 67 | 108 | 109 | 114 | 128 | 134..=136 | 156 | 163 | 164 | 180 => m & 4 != 0,
        44 | 126 | 182 => m & 8 != 0,
        154 => true,
        78 => m == 7,
        _ => false,
    }
}

pub(crate) fn biome_at(srv: &Server, x: i32, z: i32) -> &'static isrv_worldgen::biome::Biome {
    let b = srv.world.chunks.get(&(x >> 4, z >> 4)).map(|c| c.biome(x & 15, z & 15)).unwrap_or(1);
    isrv_worldgen::biome::get_or_ocean(if b == 0xFF { 1 } else { b as i32 })
}

/// adm.C(cj) canLightningStrike (비 오는 곳)
pub fn can_rain_at(srv: &Server, x: i32, y: i32, z: i32) -> bool {
    if !crate::weather::is_raining(srv) || !can_see_sky(srv, x, y, z) || precip_height(srv, x, z) > y {
        return false;
    }
    let b = biome_at(srv, x, z);
    if b.snowy {
        return false;
    }
    if can_snow_at(srv, x, y, z, false) {
        false
    } else {
        // ady.e(): enableSnow 이면 false, 아니면 enableRain
        !b.snowy && b.rain_enabled
    }
}

/// adm.e(cj, boolean) canBlockFreeze
fn can_freeze(srv: &Server, x: i32, y: i32, z: i32, no_water_adj: bool) -> bool {
    if biome_at(srv, x, z).float_temp(x, y, z) > 0.15 {
        return false;
    }
    if (0..256).contains(&y) && block_light(srv, x, y, z) < 10 {
        let s = srv.world.get(x, y, z);
        if matches!(s >> 4, 8 | 9) && s & 15 == 0 {
            if !no_water_adj {
                return true;
            }
            let water = |dx: i32, dz: i32| mat(srv.world.get(x + dx, y, z + dz)) == b'h';
            let all = water(-1, 0) && water(1, 0) && water(0, -1) && water(0, 1);
            if !all {
                return true;
            }
        }
    }
    false
}

/// adm.f(cj, boolean) canSnowAt
fn can_snow_at(srv: &Server, x: i32, y: i32, z: i32, check_light: bool) -> bool {
    if biome_at(srv, x, z).float_temp(x, y, z) > 0.15 {
        return false;
    }
    if !check_light {
        return true;
    }
    if (0..256).contains(&y) && block_light(srv, x, y, z) < 10 {
        let b = srv.world.get(x, y, z);
        if mat(b) == b'a' && snow_can_place(srv, x, y, z) {
            return true;
        }
    }
    false
}

/// ajp.d(adm, cj) BlockSnow.canPlaceBlockAt: 아래가 얼음류가 아니고, 잎이거나 다 쌓인 눈이거나 불투명 + 이동 막음
fn snow_can_place(srv: &Server, x: i32, y: i32, z: i32) -> bool {
    let below = srv.world.get(x, y - 1, z);
    let b = below >> 4;
    if b == 79 || b == 174 {
        return false;
    }
    let m = mat(below);
    if m == b'j' {
        return true;
    }
    if b == 78 && below & 15 >= 7 {
        return true;
    }
    let info = crate::mob::blocks::table().info(below);
    // afh.c() isOpaqueCube && Material.blocksMovement
    crate::block::row(b).opaque_cube && mat_blocks(m) && info.full
}

// ───────── 틱 ─────────

/// le.c 의 "tickBlocks" 단계 (le.h). 예약 틱(tickPending) 바로 뒤에 부른다.
pub fn tick(srv: &mut Server) {
    crate::weather::ensure(srv);
    // adm.D: 동굴 소리 남은 틱 −1, 플레이어 하나 골라 둘레 빛 검사(isrv 빛은 늘 맞춰 두므로 난수만 같은 수로 쓴다)
    if srv.dims.here.weather.mood > 0 {
        srv.dims.here.weather.mood -= 1;
    }
    let players: Vec<(f64, f64, f64)> = srv.players.iter().filter(|p| p.joined).map(|p| (p.x, p.y, p.z)).collect();
    if !players.is_empty() {
        let r = srv.mobs.rng();
        r.next_int_n(players.len() as i32);
        r.next_int_n(11);
        r.next_int_n(11);
        r.next_int_n(11);
    }
    // 고른 청크 (중복 없이)
    let view = srv.view;
    let mut chunks: Vec<(i32, i32)> = Vec::new();
    let mut seen = crate::fasthash::FxHashSet::default(); // ---- isrvscale ---- 중복 거르기만 (순서는 Vec);
    for &(px, _, pz) in &players {
        let (cx, cz) = ((px / 16.0).floor() as i32, (pz / 16.0).floor() as i32);
        for dx in -view..=view {
            for dz in -view..=view {
                let k = (cx + dx, cz + dz);
                if seen.insert(k) {
                    chunks.push(k);
                }
            }
        }
    }
    let speed = srv.level.rule("randomTickSpeed").trim().parse::<i32>().unwrap_or(0);
    for (cx, cz) in chunks {
        if !srv.world.is_loaded(cx, cz) {
            continue;
        }
        let (bx, bz) = (cx * 16, cz * 16);
        mood_sound(srv, bx, bz);
        // "thunder"
        if srv.mobs.rng().next_int_n(100000) == 0 && crate::weather::is_raining(srv) && crate::weather::is_thundering(srv) {
            let l = crate::weather::next_lcg(srv) >> 2;
            let (x, z) = (bx + (l & 15), bz + (l >> 8 & 15));
            let (x, y, z) = adjust_to_entity(srv, x, z);
            if can_rain_at(srv, x, y, z) {
                crate::lightning::spawn(srv, x as f64, y as f64, z as f64);
            }
        }
        // "iceandsnow"
        if srv.mobs.rng().next_int_n(16) == 0 {
            let l = crate::weather::next_lcg(srv) >> 2;
            let (x, z) = (bx + (l & 15), bz + (l >> 8 & 15));
            let y = precip_height(srv, x, z);
            if can_freeze(srv, x, y - 1, z, true) {
                tick::set_block(srv, x, y - 1, z, 79 << 4);
            }
            if crate::weather::is_raining(srv) && can_snow_at(srv, x, y, z, true) {
                tick::set_block(srv, x, y, z, 78 << 4);
            }
            if crate::weather::is_raining(srv) {
                let b = biome_at(srv, x, z);
                if !b.snowy && b.rain_enabled {
                    fill_with_rain(srv, x, y - 1, z);
                }
            }
        }
        // "tickBlocks"
        if speed > 0 {
            for sy in 0..16 {
                let has = srv.world.chunks.get(&(cx, cz)).and_then(|c| c.sections[sy].as_ref()).is_some_and(|s| s.ticks > 0);
                if !has {
                    continue;
                }
                for _ in 0..speed {
                    let l = crate::weather::next_lcg(srv) >> 2;
                    let (x, z, y) = (l & 15, l >> 8 & 15, l >> 16 & 15);
                    let (wx, wy, wz) = (bx + x, sy as i32 * 16 + y, bz + z);
                    let state = srv.world.get(wx, wy, wz);
                    if ticks_randomly(state >> 4) {
                        random_tick(srv, wx, wy, wz, state);
                    }
                }
            }
        }
    }
}

/// adm.a(int,int,amy) 의 동굴 소리 ("moodSound")
fn mood_sound(srv: &mut Server, bx: i32, bz: i32) {
    if srv.dims.here.weather.mood != 0 {
        return;
    }
    let l = crate::weather::next_lcg(srv) >> 2;
    let (x, z, y) = (bx + (l & 15), bz + (l >> 8 & 15), l >> 16 & 0xFF);
    let b = srv.world.get(x, y, z);
    if mat(b) == b'a' {
        let r = srv.mobs.rng().next_int_n(8);
        if light(srv, x, y, z) <= r && sky_light(srv, x, y, z) <= 0 {
            let (fx, fy, fz) = (x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.5);
            // adm.a(x,y,z,8.0) getClosestPlayer (관전 포함 — 정품 그대로), 거리² > 4
            let near = srv.players.iter().filter(|p| p.joined).map(|p| (p.x - fx).powi(2) + (p.y - fy).powi(2) + (p.z - fz).powi(2)).filter(|d| *d < 64.0).fold(None::<f64>, |a, d| Some(a.map_or(d, |a| a.min(d))));
            if let Some(d) = near {
                if d > 4.0 {
                    let pitch = 0.8 + srv.mobs.rng().next_float() * 0.2;
                    crate::mob::sound(srv, "ambient.cave.cave", fx, fy, fz, 0.7, pitch);
                    srv.dims.here.weather.mood = srv.mobs.rng().next_int_n(12000) + 6000;
                }
            }
        }
    }
}

/// le.a(cj) adjustPosToNearbyEntity: 강수 높이 → 그 기둥 ±3 상자 안 하늘이 보이는 산 몸 하나 (아무도 없으면 그 자리)
fn adjust_to_entity(srv: &mut Server, x: i32, z: i32) -> (i32, i32, i32) {
    let y = precip_height(srv, x, z);
    let (x0, x1) = (x as f64 - 3.0, x as f64 + 3.0);
    let (y0, y1) = (y as f64 - 3.0, 256.0 + 3.0);
    let (z0, z1) = (z as f64 - 3.0, z as f64 + 3.0);
    let inside = |px: f64, py: f64, pz: f64, w: f64, h: f64| px + w > x0 && px - w < x1 && py + h > y0 && py < y1 && pz + w > z0 && pz - w < z1;
    let mut cand: Vec<(i32, i32, i32)> = Vec::new();
    for p in srv.players.iter().filter(|p| p.joined && !p.dead) {
        let b = (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
        if inside(p.x, p.y, p.z, 0.3, 1.8) && can_see_sky(srv, b.0, b.1, b.2) {
            cand.push(b);
        }
    }
    for m in srv.mobs.list.iter().filter(|m| !m.removed && m.health > 0.0) {
        let b = (m.b.pos.x.floor() as i32, m.b.pos.y.floor() as i32, m.b.pos.z.floor() as i32);
        if inside(m.b.pos.x, m.b.pos.y, m.b.pos.z, m.b.width as f64 / 2.0, m.b.height as f64) && can_see_sky(srv, b.0, b.1, b.2) {
            cand.push(b);
        }
    }
    if cand.is_empty() {
        (x, y, z)
    } else {
        let k = srv.mobs.rng().next_int_n(cand.len() as i32) as usize;
        cand[k]
    }
}

/// afh.k(adm, cj) fillWithRain — 가마솥(afr)만: 1/20 로 물 한 칸 (3 미만)
fn fill_with_rain(srv: &mut Server, x: i32, y: i32, z: i32) {
    let s = srv.world.get(x, y, z);
    if s >> 4 != 118 {
        return;
    }
    if srv.mobs.rng().next_int_n(20) == 1 && s & 3 < 3 {
        tick::set_block_quiet(srv, x, y, z, s + 1);
    }
}

/// 무작위 틱 한 번 (afh.a(adm,cj,alz,Random))
pub fn random_tick(srv: &mut Server, x: i32, y: i32, z: i32, state: u16) {
    let id = state >> 4;
    if id >= crate::flat::EXT_FIRST && crate::flat::on() {
        if crate::mob::turtle::is_egg(state) {
            crate::mob::turtle::egg_random_tick(srv, x, y, z, state);
        }
        return;
    }
    match id {
        2 => grass(srv, x, y, z, false),
        110 => grass(srv, x, y, z, true),
        59 | 141 | 142 => crop(srv, x, y, z, state),
        // 1.12 비트·마그마 (v1122::block_tick)
        b12::BEETROOTS => crate::v1122::block_tick::beetroot_random(srv, x, y, z, state),
        b12::MAGMA => crate::v1122::block_tick::magma_random(srv, x, y, z),
        b12::FROSTED_ICE => crate::v1122::block_tick::frosted_tick(srv, x, y, z),
        // ---- fix12s-content ---- apj 코러스 꽃
        b12::CHORUS_FLOWER if b12::on() => crate::v1122::block_tick::chorus_flower_tick(srv, x, y, z),
        104 | 105 => stem(srv, x, y, z, state),
        115 => wart(srv, x, y, z, state),
        127 => cocoa(srv, x, y, z, state),
        81 => cactus(srv, x, y, z, state),
        83 => reeds(srv, x, y, z, state),
        60 => farmland(srv, x, y, z, state),
        31 | 32 | 37 | 38 | 175 | 111 => {
            check_and_drop(srv, x, y, z, state);
        }
        6 => crate::sapling::random_tick(srv, x, y, z, state),
        39 | 40 => mushroom(srv, x, y, z, state),
        18 | 161 => leaves(srv, x, y, z, state),
        106 => vine(srv, x, y, z, state),
        79 => {
            // ahp: 블록빛 > 11 − 빛막음(3) 이면 녹음 (네더는 그냥 사라짐)
            if block_light(srv, x, y, z) > 11 - crate::block::row(79).opacity as i32 {
                if srv.world.dim == -1 {
                    tick::set_block(srv, x, y, z, 0);
                } else {
                    drop_items(srv, x, y, z, state);
                    tick::set_block(srv, x, y, z, 9 << 4);
                }
            }
        }
        78 | 80 => {
            // ajp / ajo
            if block_light(srv, x, y, z) > 11 {
                drop_items(srv, x, y, z, state);
                tick::set_block(srv, x, y, z, 0);
            }
        }
        // aja: 켜진 광석(74) → 꺼진 광석(73)
        74 => tick::set_block(srv, x, y, z, 73 << 4),
        90 => portal(srv, x, y, z),
        11 => lava_fire(srv, x, y, z),
        // agl: randomTick = updateTick (흐르는 액체 갱신)
        8 | 10 => tick::liquid_scheduled(srv, x, y, z, id),
        51 => crate::fire::update_tick(srv, x, y, z),
        // ---- mods v5 3단계 ---- randomTick
        n if n >= crate::v5::block::BLOCK_FIRST => {
            crate::v5::logic::fire(srv, crate::v5::block::hook::RANDOM_TICK, x, y, z, state, 0, 0);
        }
        // 나머지(횃불·버튼·압력판·철사·고리·감지 레일·케이크·카펫·호박·레드스톤 횃불)는 randomTick 이 비어 있거나
        // 아무 일도 안 하는 updateTick (afh.b 기본) — 정품 대조: ajd/afd/akj/aki/agc/afn 는 a(…Random) 를 빈 몸으로 덮어씀
        _ => {}
    }
}

/// afh.b(adm, cj, alz, int) dropBlockAsItem (부순 사람 없음 — 2001 효과 없음)
pub fn drop_items(srv: &mut Server, x: i32, y: i32, z: i32, state: u16) {
    if !srv.level.rule_bool("doTileDrops") {
        return;
    }
    let r = srv.rand();
    for it in crate::drops::drops(state, None, r) {
        crate::entity::spawn_item(srv, x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.5, it, true);
    }
}

/// adm.g(cj) setBlockToAir 를 앞세운 afm.e: 떨구고 공기로
fn drop_and_air(srv: &mut Server, x: i32, y: i32, z: i32, state: u16) {
    drop_items(srv, x, y, z, state);
    tick::set_block(srv, x, y, z, 0);
}

// ───────── 잔디·균사체 (ahe·aib) ─────────

fn grass(srv: &mut Server, x: i32, y: i32, z: i32, mycelium: bool) {
    let up_op = crate::block::row(srv.world.get(x, y + 1, z) >> 4).opacity;
    if light_neighbors(srv, x, y + 1, z) < 4 && up_op > 2 {
        tick::set_block(srv, x, y, z, 3 << 4);
        return;
    }
    if light_neighbors(srv, x, y + 1, z) >= 9 {
        for _ in 0..4 {
            let r = srv.mobs.rng();
            let dx = r.next_int_n(3) - 1;
            let dy = r.next_int_n(5) - 3;
            let dz = r.next_int_n(3) - 1;
            let (tx, ty, tz) = (x + dx, y + dy, z + dz);
            let above = srv.world.get(tx, ty + 1, tz) >> 4;
            let t = srv.world.get(tx, ty, tz);
            // ahe 는 위 블록을 먼저, aib 는 아래 블록을 먼저 읽지만 둘 다 읽기만이라 같다
            if t == 3 << 4 && light_neighbors(srv, tx, ty + 1, tz) >= 4 && crate::block::row(above).opacity <= 2 {
                tick::set_block(srv, tx, ty, tz, if mycelium { 110 << 4 } else { 2 << 4 });
            }
        }
    }
}

// ───────── 작물 (afz·afq·aiq) ─────────

/// afz.a(afh, adm, cj) getGrowthChance
pub(crate) fn growth_chance(srv: &Server, id: u16, x: i32, y: i32, z: i32) -> f32 {
    let mut f = 1.0f32;
    for dx in -1..=1 {
        for dz in -1..=1 {
            let s = srv.world.get(x + dx, y - 1, z + dz);
            let mut g = 0.0f32;
            if s >> 4 == 60 {
                g = 1.0;
                if s & 7 > 0 {
                    g = 3.0;
                }
            }
            if dx != 0 || dz != 0 {
                g /= 4.0;
            }
            f += g;
        }
    }
    let is = |dx: i32, dz: i32| srv.world.get(x + dx, y, z + dz) >> 4 == id;
    let ew = is(-1, 0) || is(1, 0);
    let ns = is(0, -1) || is(0, 1);
    if ew && ns {
        f /= 2.0;
    } else if is(-1, -1) || is(1, -1) || is(1, 1) || is(-1, 1) {
        f /= 2.0;
    }
    f
}

/// afm.e checkAndDropBlock — 받침이 안 되면 떨구고 공기. 남으면 true
pub fn check_and_drop(srv: &mut Server, x: i32, y: i32, z: i32, state: u16) -> bool {
    if can_stay(srv, x, y, z, state) {
        return true;
    }
    if state >> 4 == 175 {
        // agi.e: 위·아래 반쪽을 함께 (위 칸은 flag 2, 아래 칸은 flag 3). 떨굼은 아래 칸이 받는다 (아래 반쪽 drops)
        let upper = state & 8 != 0;
        let (lo, hi) = if upper { (y - 1, y) } else { (y, y + 1) };
        let lower_state = srv.world.get(x, lo, z);
        if upper || lower_state >> 4 == 175 {
            // 정품: 이 블록이 아래 반쪽이면 dropBlockAsItem(아래) 후 위/아래를 지운다
            if !upper {
                drop_items(srv, x, y, z, state);
            }
        }
        if srv.world.get(x, hi, z) >> 4 == 175 {
            tick::set_block_quiet(srv, x, hi, z, 0);
        }
        if srv.world.get(x, lo, z) >> 4 == 175 {
            tick::set_block(srv, x, lo, z, 0);
        }
        return false;
    }
    drop_and_air(srv, x, y, z, state);
    false
}

/// afm.f canBlockStay (종류별 덮어쓴 것 포함)
pub fn can_stay(srv: &Server, x: i32, y: i32, z: i32, state: u16) -> bool {
    let id = state >> 4;
    let below = srv.world.get(x, y - 1, z);
    let b = below >> 4;
    match id {
        // afz.f: (빛 ≥ 8 || 하늘) && 아래가 경작지 — 줄기(ajx)도 afz.c 와 같은 받침(경작지)이지만 f 는 afm 기본
        59 | 141 | 142 | b12::BEETROOTS => (light(srv, x, y, z) >= 8 || can_see_sky(srv, x, y, z)) && b == 60,
        104 | 105 => b == 60,
        // aid.c: 영혼 모래
        115 => b == 88,
        // agb 마른 덤불: 모래·굳은 점토·색 굳은 점토·흙
        32 => matches!(b, 12 | 172 | 159 | 3),
        // akn 수련: 아래가 물(재질 h) 이고 수위 0 (y 0..255)
        111 => (0..256).contains(&y) && mat(below) == b'h' && below & 15 == 0,
        // agi 큰 꽃: 위 반쪽 → 아래가 같은 블록 / 아래 반쪽 → 위가 같은 블록 && afm 받침
        175 => {
            if state & 8 != 0 {
                b == 175
            } else {
                srv.world.get(x, y + 1, z) >> 4 == 175 && matches!(b, 2 | 3 | 60)
            }
        }
        // aia 버섯
        39 | 40 => mushroom_can_stay(srv, x, y, z),
        // 나머지 afm (풀 31·꽃 37/38·묘목 6): 잔디·흙·경작지
        _ => matches!(b, 2 | 3 | 60),
    }
}

fn crop(srv: &mut Server, x: i32, y: i32, z: i32, state: u16) {
    // afz.b: super.b(afm checkAndDropBlock) 뒤에 return 이 없다 — 떨어진 자리에서도 처음 읽은 상태로 자라기를 본다 (정품 그대로)
    check_and_drop(srv, x, y, z, state);
    if light_neighbors(srv, x, y + 1, z) >= 9 {
        let age = state & 7;
        if age < 7 {
            let f = growth_chance(srv, state >> 4, x, y, z);
            if srv.mobs.rng().next_int_n((25.0 / f) as i32 + 1) == 0 {
                tick::set_block_quiet(srv, x, y, z, (state & !7) | (age + 1));
            }
        }
    }
}

// ───────── 줄기 (ajx) ─────────

fn stem(srv: &mut Server, x: i32, y: i32, z: i32, state: u16) {
    // ajx.b 도 afz 처럼 super.b 뒤에 계속 간다
    check_and_drop(srv, x, y, z, state);
    if light_neighbors(srv, x, y + 1, z) < 9 {
        return;
    }
    let id = state >> 4;
    let fruit = if id == 104 { 86 } else { 103 };
    let f = growth_chance(srv, id, x, y, z);
    if srv.mobs.rng().next_int_n((25.0 / f) as i32 + 1) != 0 {
        return;
    }
    let age = state & 7;
    if age < 7 {
        tick::set_block_quiet(srv, x, y, z, (state & !7) | (age + 1));
        return;
    }
    // cq.c.a 가로 순서 북·동·남·서
    for (dx, dz) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
        if srv.world.get(x + dx, y, z + dz) >> 4 == fruit {
            return;
        }
    }
    let (dx, dz) = [(0, -1), (1, 0), (0, 1), (-1, 0)][srv.mobs.rng().next_int_n(4) as usize];
    let (tx, tz) = (x + dx, z + dz);
    let under = srv.world.get(tx, y - 1, tz) >> 4;
    if mat(srv.world.get(tx, y, tz)) == b'a' && matches!(under, 60 | 3 | 2) {
        // 호박은 놓을 때 방향이 상태에 들어가지만 setBlockState(N.Q()) 는 기본 상태(남쪽 0)
        tick::set_block(srv, tx, y, tz, fruit << 4);
    }
}

// ───────── 네더 사마귀 (aid) · 코코아 (afu) ─────────

fn wart(srv: &mut Server, x: i32, y: i32, z: i32, state: u16) {
    let age = state & 3;
    let mut s = state;
    if age < 3 && srv.mobs.rng().next_int_n(10) == 0 {
        s = (state & !3) | (age + 1);
        tick::set_block_quiet(srv, x, y, z, s);
    }
    check_and_drop(srv, x, y, z, s);
}

/// afu.e canBlockStay: 붙은 쪽(방향 반대) 블록이 정글 통나무 (log 17 meta 3)
fn cocoa_can_stay(srv: &Server, x: i32, y: i32, z: i32, state: u16) -> bool {
    // 방향 = 가로 색인 (meta & 3: 0 남 1 서 2 북 3 동), 붙은 칸 = 그 방향으로 한 칸
    let (dx, dz) = match state & 3 {
        0 => (0, 1),
        1 => (-1, 0),
        2 => (0, -1),
        _ => (1, 0),
    };
    let s = srv.world.get(x + dx, y, z + dz);
    s >> 4 == 17 && s & 3 == 3
}

fn cocoa(srv: &mut Server, x: i32, y: i32, z: i32, state: u16) {
    if !cocoa_can_stay(srv, x, y, z, state) {
        // afu.f: dropBlockAsItem + 공기 (flag 3)
        drop_and_air(srv, x, y, z, state);
    } else if srv.mobs.rng().next_int_n(5) == 0 {
        let age = (state >> 2) & 3;
        if age < 2 {
            tick::set_block_quiet(srv, x, y, z, (state & !12) | ((age + 1) << 2));
        }
    }
}

// ───────── 선인장 (afo) · 사탕수수 (aje) ─────────

fn is_air(srv: &Server, x: i32, y: i32, z: i32) -> bool {
    mat(srv.world.get(x, y, z)) == b'a'
}

/// afo.e canBlockStay: 옆 네 칸에 고체 재질 없음 && 아래 선인장·모래
pub fn cactus_can_stay(srv: &Server, x: i32, y: i32, z: i32) -> bool {
    for (dx, dz) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
        if mat_solid(mat(srv.world.get(x + dx, y, z + dz))) {
            return false;
        }
    }
    matches!(srv.world.get(x, y - 1, z) >> 4, 81 | 12)
}

fn cactus(srv: &mut Server, x: i32, y: i32, z: i32, state: u16) {
    if !is_air(srv, x, y + 1, z) {
        return;
    }
    let mut n = 1;
    while srv.world.get(x, y - n, z) >> 4 == 81 {
        n += 1;
    }
    if n >= 3 {
        return;
    }
    let age = state & 15;
    if age == 15 {
        tick::set_block(srv, x, y + 1, z, 81 << 4);
        tick::set_block_quiet(srv, x, y, z, 81 << 4);
        // this.a(adm, 위, 새 상태, this) — 새 선인장에 onNeighborBlockChange
        if !cactus_can_stay(srv, x, y + 1, z) {
            // afo.a: world.b(pos, true) destroyBlock (2001 효과 + 떨굼)
            crate::tick::break_block(srv, x, y + 1, z, None, true);
        }
    } else {
        tick::set_block_quiet(srv, x, y, z, (81 << 4) | (age + 1));
    }
}

/// aje.d canPlaceBlockAt: 아래가 사탕수수거나, 잔디·흙·모래이고 그 아래 옆 네 칸 중 물 재질
pub fn reeds_can_stay(srv: &Server, x: i32, y: i32, z: i32) -> bool {
    let b = srv.world.get(x, y - 1, z) >> 4;
    if b == 83 {
        return true;
    }
    if !matches!(b, 2 | 3 | 12) {
        return false;
    }
    [(0, -1), (1, 0), (0, 1), (-1, 0)].iter().any(|&(dx, dz)| mat(srv.world.get(x + dx, y - 1, z + dz)) == b'h')
}

fn reeds(srv: &mut Server, x: i32, y: i32, z: i32, state: u16) {
    // aje.e: 받침 없으면 떨구고 공기
    if srv.world.get(x, y - 1, z) >> 4 != 83 && !reeds_can_stay(srv, x, y, z) {
        drop_and_air(srv, x, y, z, state);
        return;
    }
    if !is_air(srv, x, y + 1, z) {
        return;
    }
    let mut n = 1;
    while srv.world.get(x, y - n, z) >> 4 == 83 {
        n += 1;
    }
    if n >= 3 {
        return;
    }
    let age = state & 15;
    if age == 15 {
        tick::set_block(srv, x, y + 1, z, 83 << 4);
        tick::set_block_quiet(srv, x, y, z, 83 << 4);
    } else {
        tick::set_block_quiet(srv, x, y, z, (83 << 4) | (age + 1));
    }
}

// ───────── 경작지 (ags) ─────────

fn farmland(srv: &mut Server, x: i32, y: i32, z: i32, state: u16) {
    let moist = state & 7;
    // ags.f: (−4,0,−4)..(4,1,4) 안에 물 재질
    let mut water = false;
    'o: for dx in -4..=4 {
        for dy in 0..=1 {
            for dz in -4..=4 {
                if mat(srv.world.get(x + dx, y + dy, z + dz)) == b'h' {
                    water = true;
                    break 'o;
                }
            }
        }
    }
    if !water && !can_rain_at(srv, x, y + 1, z) {
        if moist > 0 {
            tick::set_block_quiet(srv, x, y, z, (60 << 4) | (moist - 1));
        } else {
            // ags.e: 위가 작물(afz 계열)이나 줄기(ajx)면 그대로
            let up = srv.world.get(x, y + 1, z) >> 4;
            if !matches!(up, 59 | 141 | 142 | 104 | 105) {
                tick::set_block(srv, x, y, z, 3 << 4);
            }
        }
    } else if moist < 7 {
        tick::set_block_quiet(srv, x, y, z, (60 << 4) | 7);
    }
}

// ───────── 버섯 (aia) ─────────

fn mushroom_can_stay(srv: &Server, x: i32, y: i32, z: i32) -> bool {
    if !(0..256).contains(&y) {
        return false;
    }
    let below = srv.world.get(x, y - 1, z);
    if below >> 4 == 110 {
        return true;
    }
    // 흙 meta 2 = 회백토 (agf.a.c)
    if below >> 4 == 3 && below & 15 == 2 {
        return true;
    }
    // aia.c(afh) = afh.m() isFullBlock (afm.c 를 덮어씀)
    light(srv, x, y, z) < 13 && crate::mob::blocks::table().info(below).fullblock
}

fn mushroom(srv: &mut Server, x: i32, y: i32, z: i32, state: u16) {
    // afm.b → 정품 aia 는 super.b 를 부르지 않는다 (받침 검사 없음)
    if srv.mobs.rng().next_int_n(25) != 0 {
        return;
    }
    let id = state >> 4;
    let mut left = 5;
    for dx in -4..=4 {
        for dy in -1..=1 {
            for dz in -4..=4 {
                // cj.b(min,max) 순서는 x 가장 안쪽이지만 세기만 하므로 순서 무관
                if srv.world.get(x + dx, y + dy, z + dz) >> 4 == id {
                    left -= 1;
                    if left <= 0 {
                        return;
                    }
                }
            }
        }
    }
    let pick = |srv: &mut Server| {
        let r = srv.mobs.rng();
        let dx = r.next_int_n(3) - 1;
        let a = r.next_int_n(2);
        let b = r.next_int_n(2);
        let dz = r.next_int_n(3) - 1;
        (dx, a - b, dz)
    };
    let (mut px, mut py, mut pz) = (x, y, z);
    let (dx, dy, dz) = pick(srv);
    let (mut tx, mut ty, mut tz) = (px + dx, py + dy, pz + dz);
    for _ in 0..4 {
        if is_air(srv, tx, ty, tz) && mushroom_can_stay(srv, tx, ty, tz) {
            px = tx;
            py = ty;
            pz = tz;
        }
        let (dx, dy, dz) = pick(srv);
        tx = px + dx;
        ty = py + dy;
        tz = pz + dz;
    }
    if is_air(srv, tx, ty, tz) && mushroom_can_stay(srv, tx, ty, tz) {
        tick::set_block_quiet(srv, tx, ty, tz, id << 4);
    }
}

// ───────── 잎 (ahs) ─────────

thread_local! {
    /// ahs.N surroundings — 정품은 블록 객체마다 하나라 호출 사이에 남는다 (적재 안 된 경우 옛 값이 쓰인다)
    static LEAF_SCRATCH: std::cell::RefCell<Vec<i32>> = std::cell::RefCell::new(vec![0; 32 * 32 * 32]);
}

// ───────── 덩굴 106 (akk) ─────────

/// cq.c.a (수평 순서 북·동·남·서) 와 그 방향의 메타 비트 (akk.a(int): 남 1·서 2·북 4·동 8)
const VINE_DIRS: [((i32, i32), u16); 4] = [((0, -1), 4), ((1, 0), 8), ((0, 1), 1), ((-1, 0), 2)];

/// cq.e rotateY (북→동→남→서→북), cq.f rotateYCCW
fn rot_cw(k: usize) -> usize {
    (k + 1) % 4
}
fn rot_ccw(k: usize) -> usize {
    (k + 3) % 4
}
fn opposite(k: usize) -> usize {
    (k + 2) % 4
}

/// akk.c(afh) canPlaceOn: 온전한 큐브 && 재질이 막음
fn vine_support(srv: &Server, x: i32, y: i32, z: i32) -> bool {
    let info = crate::mob::blocks::table().info(srv.world.get(x, y, z));
    info.full && mat_blocks(info.mat)
}

/// akk.e(adm, cj, alz) recheckGrownSides — 이웃 바뀜 때. 붙은 면이 없으면 거짓
pub fn vine_recheck(srv: &mut Server, x: i32, y: i32, z: i32) -> bool {
    let state = srv.world.get(x, y, z);
    let mut st = state;
    for &((dx, dz), bit) in &VINE_DIRS {
        if st & bit != 0 && !vine_support(srv, x + dx, y, z + dz) {
            let up = srv.world.get(x, y + 1, z);
            if up >> 4 != 106 || up & bit == 0 {
                st &= !bit;
            }
        }
    }
    // d(alz) 는 up 도 세지만, 이웃 알림이 넘기는 상태는 세계에서 읽은 그대로(getActualState 전)라 up 은 늘 거짓 —
    // 정품 그대로 네 면이 다 없으면 (천장에만 붙은 덩굴도) 떨어진다
    if st & 15 == 0 {
        return false;
    }
    if st != state {
        tick::set_block_quiet(srv, x, y, z, st);
    }
    true
}

/// akk.a(adm, cj, alz, afh) onNeighborBlockChange: 붙을 곳이 없으면 떨굼(덩굴은 아무것도 안 떨굼) + 공기
pub fn vine_neighbor_changed(srv: &mut Server, x: i32, y: i32, z: i32) {
    if !vine_recheck(srv, x, y, z) {
        tick::set_block(srv, x, y, z, 0);
    }
}

/// akk.b updateTick (무작위 틱)
fn vine(srv: &mut Server, x: i32, y: i32, z: i32, state: u16) {
    if srv.mobs.rng().next_int_n(4) != 0 {
        return;
    }
    // 9×9×3 안에 덩굴이 5개 이상이면 더 퍼지지 않음 (자기 포함)
    let mut left = 5;
    let mut crowded = false;
    'scan: for dx in -4..=4 {
        for dz in -4..=4 {
            for dy in -1..=1 {
                if srv.world.get(x + dx, y + dy, z + dz) >> 4 == 106 {
                    left -= 1;
                    if left <= 0 {
                        crowded = true;
                        break 'scan;
                    }
                }
            }
        }
    }
    // cq.a(Random): values()[nextInt(6)] — 아래·위·북·남·서·동
    let face = srv.mobs.rng().next_int_n(6);
    let air = |srv: &Server, x: i32, y: i32, z: i32| mat(srv.world.get(x, y, z)) == b'a';
    if face == 1 && y < 255 && air(srv, x, y + 1, z) {
        // 위로
        if !crowded {
            let mut st = state;
            for &((dx, dz), bit) in &VINE_DIRS {
                if srv.mobs.rng().next_bool() || !vine_support(srv, x + dx, y + 1, z + dz) {
                    st &= !bit;
                }
            }
            if st & 15 != 0 {
                tick::set_block_quiet(srv, x, y + 1, z, (106 << 4) | (st & 15));
            }
        }
        return;
    }
    // 수평 방향이면 그 번호 (북 0·동 1·남 2·서 3)
    let horiz = match face {
        2 => Some(0),
        5 => Some(1),
        3 => Some(2),
        4 => Some(3),
        _ => None,
    };
    let side_set = horiz.is_some_and(|k| state & VINE_DIRS[k].1 != 0);
    if horiz.is_none() || side_set {
        // 아래로 (y > 1)
        if y > 1 {
            let below = srv.world.get(x, y - 1, z);
            if mat(below) == b'a' {
                let mut st = state;
                for &(_, bit) in &VINE_DIRS {
                    if srv.mobs.rng().next_bool() {
                        st &= !bit;
                    }
                }
                if st & 15 != 0 {
                    tick::set_block_quiet(srv, x, y - 1, z, (106 << 4) | (st & 15));
                }
            } else if below >> 4 == 106 {
                let mut st = below;
                for &(_, bit) in &VINE_DIRS {
                    if srv.mobs.rng().next_bool() && state & bit != 0 {
                        st |= bit;
                    }
                }
                if st & 15 != 0 {
                    tick::set_block_quiet(srv, x, y - 1, z, st);
                }
            }
        }
        return;
    }
    if crowded {
        return;
    }
    // 옆으로
    let k = horiz.unwrap();
    let ((dx, dz), bit) = VINE_DIRS[k];
    let (nx, nz) = (x + dx, z + dz);
    let n = srv.world.get(nx, y, nz);
    let ninfo = crate::mob::blocks::table().info(n);
    if ninfo.mat == b'a' {
        let (cw, ccw) = (rot_cw(k), rot_ccw(k));
        let f1 = state & VINE_DIRS[cw].1 != 0;
        let f2 = state & VINE_DIRS[ccw].1 != 0;
        let p1 = (nx + VINE_DIRS[cw].0 .0, nz + VINE_DIRS[cw].0 .1);
        let p2 = (nx + VINE_DIRS[ccw].0 .0, nz + VINE_DIRS[ccw].0 .1);
        let opp = VINE_DIRS[opposite(k)].1;
        if f1 && vine_support(srv, p1.0, y, p1.1) {
            tick::set_block_quiet(srv, nx, y, nz, (106 << 4) | VINE_DIRS[cw].1);
        } else if f2 && vine_support(srv, p2.0, y, p2.1) {
            tick::set_block_quiet(srv, nx, y, nz, (106 << 4) | VINE_DIRS[ccw].1);
        } else if f1 && air(srv, p1.0, y, p1.1) && vine_support(srv, x + VINE_DIRS[cw].0 .0, y, z + VINE_DIRS[cw].0 .1) {
            tick::set_block_quiet(srv, p1.0, y, p1.1, (106 << 4) | opp);
        } else if f2 && air(srv, p2.0, y, p2.1) && vine_support(srv, x + VINE_DIRS[ccw].0 .0, y, z + VINE_DIRS[ccw].0 .1) {
            tick::set_block_quiet(srv, p2.0, y, p2.1, (106 << 4) | opp);
        } else if vine_support(srv, nx, y + 1, nz) {
            // 정품 그대로: 면 없는 기본 상태(위에만 붙음)로 놓는다
            tick::set_block_quiet(srv, nx, y, nz, 106 << 4);
        }
    } else if ninfo.mopaque && ninfo.full {
        tick::set_block_quiet(srv, x, y, z, state | bit);
    }
}

fn area_loaded(srv: &Server, x0: i32, z0: i32, x1: i32, z1: i32) -> bool {
    for cx in (x0 >> 4)..=(x1 >> 4) {
        for cz in (z0 >> 4)..=(z1 >> 4) {
            if !srv.world.is_loaded(cx, cz) {
                return false;
            }
        }
    }
    true
}

fn leaves(srv: &mut Server, x: i32, y: i32, z: i32, state: u16) {
    // decayable = meta & 4 == 0, check_decay = meta & 8
    if state & 8 == 0 || state & 4 != 0 {
        return;
    }
    const R: i32 = 4;
    const S: usize = 32;
    const SS: usize = S * S;
    const H: i32 = 16;
    // adm.a(cj, cj) isAreaLoaded: to.y >= 0 && from.y < 256 이면 청크만 본다
    let loaded = (y + R + 1) >= 0 && (y - R - 1) < 256 && area_loaded(srv, x - R - 1, z - R - 1, x + R + 1, z + R + 1);
    let center = LEAF_SCRATCH.with(|n| {
        let mut n = n.borrow_mut();
        let idx = |a: i32, b: i32, c: i32| (a + H) as usize * SS + (b + H) as usize * S + (c + H) as usize;
        if loaded {
            for i in -R..=R {
                for j in -R..=R {
                    for k in -R..=R {
                        let b = srv.world.get(x + i, y + j, z + k);
                        let v = if matches!(b >> 4, 17 | 162) {
                            0
                        } else if mat(b) == b'j' {
                            -2
                        } else {
                            -1
                        };
                        n[idx(i, j, k)] = v;
                    }
                }
            }
            for l in 1..=4 {
                for i in -R..=R {
                    for j in -R..=R {
                        for k in -R..=R {
                            if n[idx(i, j, k)] == l - 1 {
                                for (a, b, c) in [(i - 1, j, k), (i + 1, j, k), (i, j - 1, k), (i, j + 1, k), (i, j, k - 1), (i, j, k + 1)] {
                                    if n[idx(a, b, c)] == -2 {
                                        n[idx(a, b, c)] = l;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        n[idx(0, 0, 0)]
    });
    if center >= 0 {
        tick::set_block_quiet(srv, x, y, z, state & !8);
    } else {
        // ahs.e: dropBlockAsItem + 공기
        drop_and_air(srv, x, y, z, state);
    }
}

/// 통나무(ahw.b)·잎(ahs.b) breakBlock: 둘레 잎에 check_decay 를 켠다 (flag 4)
pub fn mark_leaves(srv: &mut Server, x: i32, y: i32, z: i32, old_id: u16) {
    let r = match old_id {
        17 | 162 => 4,
        18 | 161 => 1,
        _ => return,
    };
    let rl = r + 1;
    if !(y + rl >= 0 && y - rl < 256 && area_loaded(srv, x - rl, z - rl, x + rl, z + rl)) {
        return;
    }
    for dx in -r..=r {
        for dy in -r..=r {
            for dz in -r..=r {
                let (tx, ty, tz) = (x + dx, y + dy, z + dz);
                let s = srv.world.get(tx, ty, tz);
                if mat(s) == b'j' && s & 8 == 0 {
                    srv.world.set(tx, ty, tz, s | 8);
                }
            }
        }
    }
}

// ───────── 포탈 (aip) · 용암 (ajw) ─────────

fn portal(srv: &mut Server, x: i32, y: i32, z: i32) {
    // aip.b: super(ahj).b 는 비어 있다. t.d() isSurfaceWorld = 겉세계
    let diff = srv.level.difficulty() as i32;
    if srv.world.dim == 0 && srv.level.rule_bool("doMobSpawning") && srv.mobs.rng().next_int_n(2000) < diff {
        let mut py = y;
        while !solid_top(srv, x, py, z) && py > 0 {
            py -= 1;
        }
        let up = srv.world.get(x, py + 1, z);
        // 정품: 처음 y(pos.o()) > 0 을 본다 (내려간 py 가 아니라)
        if y > 0 && !crate::mob::blocks::table().info(up).normal {
            let eid = crate::mob::summon(srv, crate::mob::Kind::PigZombie, x as f64 + 0.5, py as f64 + 1.1, z as f64 + 0.5);
            // ☃.aj = ☃.aq() timeUntilPortal = getPortalCooldown (몹 300)
            srv.dims.here.portal.entry(eid).or_default().cooldown = 300;
        }
    }
}

/// ajw.m getCanBlockBurn: 그 칸 재질이 탈 수 있나
fn can_burn(srv: &Server, x: i32, y: i32, z: i32) -> bool {
    let s = srv.world.get(x, y, z);
    // ---- engfix ---- v5 모드 블록엔 재질이 없다: 불 성질(flammability)이 있으면 탄다 (근사 — 포지 isFlammable 기준, 정품 재질 표 아님)
    if s >> 4 >= crate::v5::BLOCK_MIN {
        return crate::fire::flammability(s >> 4) > 0;
    }
    mat_burns(mat(s))
}

/// ajw.f isSurroundingBlockFlammable: 여섯 이웃 (cq.values 순서 아래·위·북·남·서·동)
fn flammable_around(srv: &Server, x: i32, y: i32, z: i32) -> bool {
    [(0, -1, 0), (0, 1, 0), (0, 0, -1), (0, 0, 1), (-1, 0, 0), (1, 0, 0)].iter().any(|&(dx, dy, dz)| can_burn(srv, x + dx, y + dy, z + dz))
}

fn lava_fire(srv: &mut Server, x: i32, y: i32, z: i32) {
    if !srv.level.rule_bool("doFireTick") {
        return;
    }
    let n = srv.mobs.rng().next_int_n(3);
    if n > 0 {
        let (mut px, mut py, mut pz) = (x, y, z);
        for _ in 0..n {
            let r = srv.mobs.rng();
            let dx = r.next_int_n(3) - 1;
            let dz = r.next_int_n(3) - 1;
            px += dx;
            py += 1;
            pz += dz;
            let m = mat_cell(srv.world.get(px, py, pz));
            if m == b'a' {
                if flammable_around(srv, px, py, pz) {
                    tick::set_block(srv, px, py, pz, 51 << 4);
                    return;
                }
            } else if mat_blocks(m) {
                return;
            }
        }
    } else {
        for _ in 0..3 {
            let r = srv.mobs.rng();
            let dx = r.next_int_n(3) - 1;
            let dz = r.next_int_n(3) - 1;
            let (px, pz) = (x + dx, z + dz);
            if mat_cell(srv.world.get(px, y + 1, pz)) == b'a' && can_burn(srv, px, y, pz) {
                tick::set_block(srv, px, y + 1, pz, 51 << 4);
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::nbt::Tag;

    /// 하늘빛 있는 겉세계 평지 (classic: y=0 기반암, 1..2 흙, 3 잔디, 4 부터 공기)
    pub(crate) fn overworld(tag: &str) -> Server {
        // test_server 는 엔드(1) 세계라 하늘빛이 없다 — 같은 자리에 겉세계 World 를 새로 끼운다
        let mut s = crate::server::test_server(tag, 1);
        let dir = crate::scratch().join(format!("ow-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        s.world = crate::world::World::new(&dir, 0, Box::new(crate::gen::FlatGen::classic()));
        for cx in -3..=3 {
            for cz in -3..=3 {
                s.world.load_chunk(cx, cz);
            }
        }
        s.level.data.set("raining", Tag::Byte(0));
        s
    }

    fn srv(tag: &str) -> Server {
        overworld(tag)
    }

    pub(crate) fn add_player(s: &mut Server, x: f64, y: f64, z: f64) -> std::sync::mpsc::Receiver<crate::conn::Msg> {
        let (conn, rx) = crate::conn::Conn::test();
        let eid = 900 + s.players.len() as i32;
        let mut p = crate::player::Player::new(eid, format!("p{eid}"), eid as u128, conn);
        p.joined = true;
        p.x = x;
        p.y = y;
        p.z = z;
        s.players.push(p);
        rx
    }

    #[test]
    fn table_matches_vanilla_count() {
        // 정품 jar 에서 afh.y() 가 참인 블록은 49개
        // ---- isrv12 ---- 198 이상은 1.12 블록 (비트 207·마그마 213, 1.12 서버에서만 놓임)
        assert_eq!(RANDOM_TICK.iter().filter(|&&i| i < 198).count(), 49);
        assert!(ticks_randomly(59) && ticks_randomly(2) && !ticks_randomly(9) && !ticks_randomly(1));
    }

    #[test]
    fn section_tick_count_follows_blocks() {
        let mut s = srv("rt-count");
        let c = |s: &Server| s.world.chunks.get(&(0, 0)).unwrap().sections[0].as_ref().unwrap().ticks;
        // 평지 바닥: 잔디 256칸이 무작위 틱 블록
        assert_eq!(c(&s), 256);
        tick::set_block(&mut s, 1, 3, 1, 3 << 4);
        assert_eq!(c(&s), 255);
        tick::set_block(&mut s, 1, 4, 1, 59 << 4);
        assert_eq!(c(&s), 256);
    }

    #[test]
    fn growth_chance_matches_hand_calc() {
        let mut s = srv("rt-chance");
        // 가운데 마른 경작지 + 밀, 둘레는 잔디 → f = 1 + 1 = 2 (정품 afz.a: 가운데는 /4 안 함)
        tick::set_block(&mut s, 2, 3, 2, 60 << 4);
        tick::set_block(&mut s, 2, 4, 2, 59 << 4);
        assert_eq!(growth_chance(&s, 59, 2, 4, 2), 2.0);
        // 가운데 젖은 경작지(3) + 옆 넷 젖은 경작지(3/4 씩) → 1 + 3 + 4×0.75 = 7
        for (dx, dz) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
            tick::set_block(&mut s, 2 + dx, 3, 2 + dz, (60 << 4) | 7);
        }
        assert_eq!(growth_chance(&s, 59, 2, 4, 2), 7.0);
        // 같은 작물이 동서와 남북 모두 있으면 반
        tick::set_block(&mut s, 3, 4, 2, 59 << 4);
        tick::set_block(&mut s, 2, 4, 3, 59 << 4);
        assert_eq!(growth_chance(&s, 59, 2, 4, 2), 3.5);
    }

    #[test]
    fn wheat_grows_and_drops_without_farmland() {
        let mut s = srv("rt-wheat");
        tick::set_block(&mut s, 2, 3, 2, (60 << 4) | 7);
        tick::set_block(&mut s, 2, 4, 2, 59 << 4);
        for _ in 0..2000 {
            let st = s.world.get(2, 4, 2);
            random_tick(&mut s, 2, 4, 2, st);
        }
        assert_eq!(s.world.get(2, 4, 2), (59 << 4) | 7, "다 자람");
        // 받침을 흙으로 바꾸면 다음 무작위 틱에 떨어진다 (afm.e)
        s.world.set(2, 3, 2, 3 << 4);
        let st = s.world.get(2, 4, 2);
        random_tick(&mut s, 2, 4, 2, st);
        let wheat_items = s.entities.iter().filter(|e| matches!(&e.kind, crate::entity::Kind::Item { item, .. } if item.id == 296)).count();
        assert!(wheat_items >= 1, "밀 아이템");
    }

    #[test]
    fn grass_spreads_to_lit_dirt_and_dies_under_stone() {
        let mut s = srv("rt-grass");
        // 잔디 한 칸만 남기고 둘레를 흙으로
        for x in 0..5 {
            for z in 0..5 {
                s.world.set(x, 3, z, 3 << 4);
            }
        }
        s.world.set(2, 3, 2, 2 << 4);
        for _ in 0..200 {
            random_tick(&mut s, 2, 3, 2, 2 << 4);
        }
        let grass = (0..5).flat_map(|x| (0..5).map(move |z| (x, z))).filter(|&(x, z)| s.world.get(x, 3, z) >> 4 == 2).count();
        assert!(grass > 1, "번짐 {grass}");
        // 위를 돌로 덮으면 (빛 < 4, 빛막음 255 > 2) 흙이 된다
        tick::set_block(&mut s, 2, 4, 2, 1 << 4);
        for x in 1..4 {
            for z in 1..4 {
                if (x, z) != (2, 2) {
                    tick::set_block(&mut s, x, 4, z, 1 << 4);
                }
            }
        }
        tick::set_block(&mut s, 2, 5, 2, 1 << 4);
        let l = light_neighbors(&s, 2, 4, 2);
        let st = s.world.get(2, 3, 2);
        random_tick(&mut s, 2, 3, 2, st);
        assert_eq!(s.world.get(2, 3, 2) >> 4, 3, "어두우면 흙 (빛 {l})");
    }

    #[test]
    fn leaves_decay_only_without_log() {
        let mut s = srv("rt-leaves");
        // 통나무 하나 + 붙은 잎(check_decay) + 6칸 떨어진 잎(check_decay)
        tick::set_block(&mut s, 2, 4, 2, 17 << 4);
        s.world.set(2, 5, 2, (18 << 4) | 8);
        s.world.set(9, 5, 9, (18 << 4) | 8);
        random_tick(&mut s, 2, 5, 2, (18 << 4) | 8);
        assert_eq!(s.world.get(2, 5, 2), 18 << 4, "통나무 옆 잎은 check_decay 만 꺼짐");
        random_tick(&mut s, 9, 5, 9, (18 << 4) | 8);
        assert_eq!(s.world.get(9, 5, 9), 0, "떨어진 잎은 썩음");
        // 통나무를 부수면 (ahw.b) 둘레 잎에 check_decay 가 켜진다
        tick::set_block(&mut s, 2, 4, 2, 0);
        assert_eq!(s.world.get(2, 5, 2), (18 << 4) | 8);
        // 놓은 잎(decayable 아님, meta 4)은 안 썩는다
        s.world.set(9, 5, 9, (18 << 4) | 4 | 8);
        random_tick(&mut s, 9, 5, 9, (18 << 4) | 4 | 8);
        assert_eq!(s.world.get(9, 5, 9) >> 4, 18);
    }

    #[test]
    fn vine_grows_down_and_drops_without_support() {
        let mut s = srv("rt-vine");
        for y in 4..12 {
            crate::tick::set_block_quiet(&mut s, 1, y, 0, 1 << 4);
        }
        // 동쪽(x+1) 돌에 붙은 덩굴 (동 = 8)
        crate::tick::set_block_quiet(&mut s, 0, 10, 0, (106 << 4) | 8);
        for _ in 0..400 {
            let st = s.world.get(0, 10, 0);
            vine(&mut s, 0, 10, 0, st);
        }
        let below = s.world.get(0, 9, 0);
        assert_eq!(below, (106 << 4) | 8, "아래로 같은 면으로 자람");
        // 위로 자란 것도 붙을 데가 있는 면만
        let up = s.world.get(0, 11, 0);
        assert!(up >> 4 != 106 || up == (106 << 4) | 8, "위 {up}");
        // 뒤 돌을 치워도 위 칸이 같은 면 덩굴이면 매달려 남음 (akk.e)
        crate::tick::set_block(&mut s, 1, 9, 0, 0);
        assert_eq!(s.world.get(0, 9, 0), (106 << 4) | 8, "위 덩굴에 매달림");
        // 혼자인 덩굴은 뒤 돌이 없어지면 사라짐
        crate::tick::set_block_quiet(&mut s, 6, 8, 5, 1 << 4);
        crate::tick::set_block_quiet(&mut s, 5, 8, 5, (106 << 4) | 8);
        crate::tick::set_block(&mut s, 6, 8, 5, 0);
        assert_eq!(s.world.get(5, 8, 5), 0, "붙을 곳 없는 덩굴은 사라짐");
    }

    #[test]
    fn cactus_and_reeds_stop_at_three() {
        let mut s = srv("rt-cactus");
        tick::set_block(&mut s, 2, 3, 2, 12 << 4);
        tick::set_block(&mut s, 2, 4, 2, 81 << 4);
        for _ in 0..200 {
            for y in 4..8 {
                let st = s.world.get(2, y, 2);
                if st >> 4 == 81 {
                    random_tick(&mut s, 2, y, 2, st);
                }
            }
        }
        let h = (4..10).filter(|&y| s.world.get(2, y, 2) >> 4 == 81).count();
        assert_eq!(h, 3, "선인장 높이 3");
        // 사탕수수: 물 옆 모래
        tick::set_block(&mut s, 6, 3, 6, 12 << 4);
        tick::set_block(&mut s, 7, 3, 6, 9 << 4);
        tick::set_block(&mut s, 6, 4, 6, 83 << 4);
        for _ in 0..200 {
            for y in 4..8 {
                let st = s.world.get(6, y, 6);
                if st >> 4 == 83 {
                    random_tick(&mut s, 6, y, 6, st);
                }
            }
        }
        let h = (4..10).filter(|&y| s.world.get(6, y, 6) >> 4 == 83).count();
        assert_eq!(h, 3, "사탕수수 높이 3");
    }

    #[test]
    fn farmland_dries_to_dirt_without_water() {
        let mut s = srv("rt-farm");
        tick::set_block(&mut s, 2, 3, 2, (60 << 4) | 2);
        for _ in 0..3 {
            let st = s.world.get(2, 3, 2);
        random_tick(&mut s, 2, 3, 2, st);
        }
        assert_eq!(s.world.get(2, 3, 2), 3 << 4, "2 → 1 → 0 → 흙");
        // 물이 4칸 안이면 7 로
        tick::set_block(&mut s, 5, 3, 5, 60 << 4);
        s.world.set(9, 3, 5, 9 << 4);
        random_tick(&mut s, 5, 3, 5, 60 << 4);
        assert_eq!(s.world.get(5, 3, 5), (60 << 4) | 7);
    }

    #[test]
    fn ice_forms_in_cold_biome_and_snow_when_raining() {
        let mut s = srv("rt-ice");
        let _rx = add_player(&mut s, 8.0, 4.0, 8.0);
        // 청크 (0,0) 을 얼음 평원(12)으로, 바닥 한 칸을 물로
        s.world.chunks.get_mut(&(0, 0)).unwrap().biomes = [12; 256];
        for x in 0..16 {
            for z in 0..16 {
                s.world.set(x, 3, z, 9 << 4);
            }
        }
        crate::weather::ensure(&mut s);
        for _ in 0..3000 {
            tick(&mut s);
        }
        let ice = (0..16).flat_map(|x| (0..16).map(move |z| (x, z))).filter(|&(x, z)| s.world.get(x, 3, z) >> 4 == 79).count();
        assert!(ice > 0, "얼음 {ice}");
        // 비 + 얼음 위 → 눈 덮개 (canSnowAt: 얼음 위에는 못 놓음 → 돌 위로 시험)
        for x in 0..16 {
            for z in 0..16 {
                s.world.set(x, 3, z, 1 << 4);
            }
        }
        s.level.data.set("raining", Tag::Byte(1));
        s.level.data.set("rainTime", Tag::Int(100000));
        for _ in 0..3000 {
            crate::weather::tick(&mut s);
            tick(&mut s);
        }
        let snow = (0..16).flat_map(|x| (0..16).map(move |z| (x, z))).filter(|&(x, z)| s.world.get(x, 4, z) >> 4 == 78).count();
        assert!(snow > 0, "눈 {snow}");
    }

    #[test]
    fn fire_burns_out_on_stone_and_spreads_to_planks() {
        let mut s = srv("rt-fire");
        // 돌 바닥 위 불: 이웃에 탈 것이 없으면 나이 > 3 이 되면 꺼진다
        tick::set_block(&mut s, 2, 3, 2, 1 << 4);
        tick::set_block(&mut s, 2, 4, 2, 51 << 4);
        for _ in 0..20 {
            crate::fire::update_tick(&mut s, 2, 4, 2);
        }
        assert_eq!(s.world.get(2, 4, 2), 0, "돌 위 불은 꺼짐");
        // 판자 탑 옆 불: 결국 판자가 타서 사라지거나 불로 바뀐다
        for y in 4..8 {
            tick::set_block(&mut s, 9, y, 9, 5 << 4);
        }
        tick::set_block(&mut s, 10, 4, 9, 51 << 4);
        for _ in 0..400 {
            if s.world.get(10, 4, 9) >> 4 == 51 {
                crate::fire::update_tick(&mut s, 10, 4, 9);
            }
            for y in 4..9 {
                for (dx, dz) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
                    if s.world.get(9 + dx, y, 9 + dz) >> 4 == 51 {
                        crate::fire::update_tick(&mut s, 9 + dx, y, 9 + dz);
                    }
                }
            }
        }
        let planks = (4..8).filter(|&y| s.world.get(9, y, 9) >> 4 == 5).count();
        assert!(planks < 4, "판자 남음 {planks}");
    }

    #[test]
    fn redstone_ore_and_snow_melt() {
        let mut s = srv("rt-ore");
        tick::set_block(&mut s, 2, 4, 2, 74 << 4);
        random_tick(&mut s, 2, 4, 2, 74 << 4);
        assert_eq!(s.world.get(2, 4, 2), 73 << 4);
        // 눈 덮개 옆 횃불(빛 14 → 이웃 13 > 11) 이면 녹는다
        tick::set_block(&mut s, 6, 4, 6, 78 << 4);
        tick::set_block(&mut s, 7, 4, 6, 50 << 4 | 5);
        assert!(block_light(&s, 6, 4, 6) > 11, "블록빛 {}", block_light(&s, 6, 4, 6));
        random_tick(&mut s, 6, 4, 6, 78 << 4);
        assert_eq!(s.world.get(6, 4, 6), 0);
    }

    #[test]
    fn plants_drop_on_neighbor_change_without_break_effect() {
        let mut s = srv("rt-bush-nb");
        // 빨간 꽃 (2,4,2) — 아래 잔디를 돌로 바꾸면 이웃 알림으로 떨어짐
        tick::set_block(&mut s, 2, 4, 2, 38 << 4);
        let before = s.entities.len();
        tick::set_block(&mut s, 2, 3, 2, 1 << 4);
        assert_eq!(s.world.get(2, 4, 2), 0);
        assert!(s.entities[before..].iter().any(|e| matches!(&e.kind, crate::entity::Kind::Item { item, .. } if item.id == 38)));
        // 마른 덤불은 흙에선 버팀, 잔디로 바뀌면 떨어짐
        tick::set_block(&mut s, 4, 3, 4, 3 << 4);
        tick::set_block(&mut s, 4, 4, 4, 32 << 4);
        tick::set_block(&mut s, 5, 4, 4, 1 << 4);
        assert_eq!(s.world.get(4, 4, 4) >> 4, 32);
        tick::set_block(&mut s, 4, 3, 4, 2 << 4);
        assert_eq!(s.world.get(4, 4, 4), 0);
        // 큰 꽃: 아래 받침을 없애면 두 칸 다 사라지고 하나만 떨굼
        tick::set_block_quiet(&mut s, 6, 4, 6, (175 << 4) | 4);
        tick::set_block_quiet(&mut s, 6, 5, 6, (175 << 4) | 8);
        let before = s.entities.len();
        tick::set_block(&mut s, 6, 3, 6, 1 << 4);
        assert_eq!((s.world.get(6, 4, 6), s.world.get(6, 5, 6)), (0, 0));
        assert_eq!(s.entities.len() - before, 1);
    }

    /// 정품 무작위 틱이 빈 블록 (afh.y() 는 참이지만 a(adm,cj,alz,Random) 를 비워 덮거나 b() 가 없음):
    /// 버튼 afn·압력판 afd·감지 레일 agc·레드스톤 횃불 ajd·철사 aki·고리 akj 는 a() 가 비었고,
    /// 횃불 akf·케이크 afp·카펫 aks·호박 aiv 는 b() 가 afh 기본(빈 것). 눌린 버튼·켜진 감지 레일도 그대로
    #[test]
    fn empty_random_ticks_change_nothing() {
        let mut s = srv("rt-empty");
        let cases: &[u16] = &[(77 << 4) | 8 | 1, (143 << 4) | 8 | 1, (70 << 4) | 1, (28 << 4) | 8, (75 << 4) | 5, (132 << 4) | 1, (131 << 4) | 8, (50 << 4) | 5, (92 << 4) | 2, (171 << 4) | 3, (86 << 4) | 1];
        for (k, &st) in cases.iter().enumerate() {
            let (x, z) = (k as i32 * 2 - 10, 2);
            tick::set_block_quiet(&mut s, x, 4, z, st);
            random_tick(&mut s, x, 4, z, st);
            assert_eq!(s.world.get(x, 4, z), st, "{st:#x}");
        }
    }
}
