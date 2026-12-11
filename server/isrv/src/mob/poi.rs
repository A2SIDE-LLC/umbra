//! ---- raid1165 ---- 1.16 PoiManager azo 대신 블록을 직접 훑는 관심 지점 찾기 (1.16.5 서버에서만 부름).
//!
//! 정품 1.16.5: 관심 지점(PoiType azr)은 블록 상태로 정해지고(azr 의 상태 집합) 청크 구역(16³)마다 PoiSection 에 모인다.
//! isrv 는 PoiSection 을 따로 들고 있지 않고, 찾을 때마다 그 구역들의 칸을 훑는다 (값은 같고 느림 — 부르는 곳이 드묾:
//! 벌 BeeLocateHiveGoal 200 틱마다, 습격 시작·중심 옮기기).
//!
//! 「차 있음(isOccupied)」: 정품은 주민 Brain 이 직업 블록·침대·종 표를 가져가면(acquireTicket) 차 있다. isrv 주민은 1.8 몸이라
//! 표를 안 가져간다 → **근사: 그 지점 48 칸 안(정품 AcquirePoi 찾기 반지름)에 살아 있는 주민이 있으면 차 있음**. docs/lanes/raid1165.md 「미확인」.

use crate::world::World;

/// azr 의 종류 중 마을 판정·습격 중심에 쓰는 것 (주민이 표를 가져가는 것)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Poi {
    /// 직업 블록 (azr d..q)
    Job,
    /// azr.r home — 침대 머리 칸
    Home,
    /// azr.s meeting — 종
    Meeting,
    /// azr.t beehive · azr.u bee_nest (표 0 — 차 있지 않음)
    Hive,
}

/// 확장 블록 이름 → 관심 지점 종류
fn ext_poi(name: &str) -> Option<Poi> {
    Some(match name {
        // azr d..q: 대장장이 용광로·정육점 훈연기·지도 제작대·성직자 양조대(1.8 117)·농부 퇴비통·어부 통·화살 제작대·가죽 가마솥(1.8 118)·
        // 사서 독서대·석공 석재 절단기·양치기 베틀·도구 대장장이대·무기 숫돌
        "blast_furnace" | "smoker" | "cartography_table" | "composter" | "barrel" | "fletching_table" | "lectern" | "stonecutter" | "loom" | "smithing_table" | "grindstone" => Poi::Job,
        "bell" => Poi::Meeting,
        "beehive" | "bee_nest" => Poi::Hive,
        _ => return None,
    })
}

/// 칸 하나가 관심 지점인가 (1.16.5 서버 번호)
pub fn poi_of(raw: u16) -> Option<Poi> {
    let id = raw >> 4;
    match id {
        // 침대 26: 머리 칸(비트 8) — azr.r 은 part=head 상태만
        26 if raw & 8 != 0 => Some(Poi::Home),
        // 양조대 117 · 가마솥 118 (1.8 번호 그대로인 직업 블록)
        117 | 118 => Some(Poi::Job),
        _ if id >= crate::flat::EXT_FIRST => crate::flat::ext(raw).and_then(|(b, _)| ext_poi(b.local())),
        _ => None,
    }
}

/// 칸 훑기: 중심 블록에서 정육면체 ±r 안 구역의 관심 지점 (pred 로 거름). 올라온 청크만
pub fn scan(w: &World, c: (i32, i32, i32), r: i32, pred: impl Fn(Poi) -> bool) -> Vec<((i32, i32, i32), Poi)> {
    let mut out = Vec::new();
    let (sx0, sx1) = ((c.0 - r) >> 4, (c.0 + r) >> 4);
    let (sz0, sz1) = ((c.2 - r) >> 4, (c.2 + r) >> 4);
    let (sy0, sy1) = (((c.1 - r).max(0)) >> 4, ((c.1 + r).min(255)) >> 4);
    for cx in sx0..=sx1 {
        for cz in sz0..=sz1 {
            let Some(ch) = w.chunks.get(&(cx, cz)) else { continue };
            for sy in sy0..=sy1 {
                let Some(sec) = &ch.sections[sy as usize] else { continue };
                if sec.count == 0 {
                    continue;
                }
                for (i, &raw) in sec.blocks.iter().enumerate() {
                    if raw < (26 << 4) {
                        continue;
                    }
                    let Some(p) = poi_of(raw) else { continue };
                    if !pred(p) {
                        continue;
                    }
                    let (x, y, z) = (cx * 16 + (i & 15) as i32, sy * 16 + (i >> 8) as i32, cz * 16 + ((i >> 4) & 15) as i32);
                    out.push(((x, y, z), p));
                }
            }
        }
    }
    out
}

/// Vec3i.distSqr(Vec3i) (중심 맞춤: this + 0.5)
pub fn dist_sqr(a: (i32, i32, i32), b: (i32, i32, i32)) -> f64 {
    let d = |p: i32, q: i32| p as f64 + 0.5 - q as f64;
    d(a.0, b.0).powi(2) + d(a.1, b.1).powi(2) + d(a.2, b.2).powi(2)
}

/// azo.c(pred, pos, radius, occupancy): 거리² ≤ r² 인 지점들
pub fn in_range(w: &World, c: (i32, i32, i32), r: i32, pred: impl Fn(Poi) -> bool) -> Vec<((i32, i32, i32), Poi)> {
    let r2 = (r * r) as f64;
    scan(w, c, r, pred).into_iter().filter(|(p, _)| dist_sqr(*p, c) <= r2).collect()
}

/// 차 있음 근사 (위 머리말): 48 칸 안 살아 있는 주민
pub fn occupied(villagers: &[(f64, f64, f64)], p: (i32, i32, i32)) -> bool {
    villagers.iter().any(|v| (v.0 - (p.0 as f64 + 0.5)).powi(2) + (v.1 - (p.1 as f64 + 0.5)).powi(2) + (v.2 - (p.2 as f64 + 0.5)).powi(2) <= 48.0 * 48.0)
}

/// 구역 좌표
pub fn section(p: (i32, i32, i32)) -> (i32, i32, i32) {
    (p.0 >> 4, p.1 >> 4, p.2 >> 4)
}

/// aag.b(gp) sectionsToVillage → aag.a_(fx) isVillage (≤ 1): 구역 거리(26 이웃 = 체비셰프) 1 안에 「차 있는」 관심 지점이 있는 구역.
/// 정품 azo.f(long): 그 구역에 차 있는 지점(azr.b 아무 종류 · azo.b.b IS_OCCUPIED)이 하나라도
pub fn is_village(w: &World, villagers: &[(f64, f64, f64)], p: (i32, i32, i32)) -> bool {
    sections_to_village(w, villagers, p, 1) <= 1
}

/// 구역 거리 (max 까지만 셈 — 넘으면 7, 정품 SectionTracker 최대 단계 7)
pub fn sections_to_village(w: &World, villagers: &[(f64, f64, f64)], p: (i32, i32, i32), max: i32) -> i32 {
    let s = section(p);
    let mut best = 7;
    for d in 0..=max.min(6) {
        // 체비셰프 거리 d 의 껍질만
        for dx in -d..=d {
            for dy in -d..=d {
                for dz in -d..=d {
                    if dx.abs().max(dy.abs()).max(dz.abs()) != d {
                        continue;
                    }
                    let (sx, sy, sz) = (s.0 + dx, s.1 + dy, s.2 + dz);
                    if !(0..16).contains(&sy) {
                        continue;
                    }
                    if section_occupied(w, villagers, sx, sy, sz) {
                        best = d;
                        return best;
                    }
                }
            }
        }
    }
    best
}

fn section_occupied(w: &World, villagers: &[(f64, f64, f64)], sx: i32, sy: i32, sz: i32) -> bool {
    let Some(ch) = w.chunks.get(&(sx, sz)) else { return false };
    let Some(sec) = &ch.sections[sy as usize] else { return false };
    if sec.count == 0 {
        return false;
    }
    sec.blocks.iter().enumerate().any(|(i, &raw)| {
        raw >= (26 << 4) && poi_of(raw).is_some_and(|k| k != Poi::Hive) && occupied(villagers, (sx * 16 + (i & 15) as i32, sy * 16 + (i >> 8) as i32, sz * 16 + ((i >> 4) & 15) as i32))
    })
}
