//! (v2) 엔티티 읽기 — 우리 클라가 그리는 범위 안의 것만.
use crate::rt::read_out;
use crate::sys;
use crate::types::EntityV2;
use alloc::string::String;
use alloc::vec::Vec;

/// 엔티티 목록.
pub fn entities() -> Vec<EntityV2> {
    read_out(64 * EntityV2::SIZE, |p, l| unsafe { sys::entities(p, l) })
        .map(|b| b.chunks_exact(EntityV2::SIZE).map(EntityV2::from_bytes).collect())
        .unwrap_or_default()
}

/// 표시 이름 (플레이어 이름/이름표, § 색 코드 포함 가능). 없으면 `None`.
pub fn name(id: i32) -> Option<String> {
    let b = read_out(64, |p, l| unsafe { sys::entity_name(id, p, l) })?;
    String::from_utf8(b).ok()
}

/// (sbwengine 11) 그 엔티티(내 id 면 나)의 정품 팀 이름 — 서버가 보낸 팀 패킷(S3E)으로 아는 것, 정품 `Entity.getTeam()`.
/// 플레이어만 (정품 클라도 몹 팀은 모른다). 팀 없음·엔티티 없음 = `None`
pub fn team(id: i32) -> Option<String> {
    let b = read_out(32, |p, l| unsafe { sys::entity_team(id, p, l) })?;
    String::from_utf8(b).ok()
}

/// (sbwengine 11) 같은 팀인가 — 정품 `Entity.isOnSameTeam` (1.20 `isAlliedTo`, SBW SeekTool.IS_FRIENDLY): 둘 다 팀이 있고 같은 팀
pub fn same_team(a: i32, b: i32) -> bool {
    matches!((team(a), team(b)), (Some(x), Some(y)) if x == y)
}

/// 내 플레이어 엔티티 id (v3 이상 모드 — `self_id` import). 아직 입장 전이면 `None`.
/// 게임이 넘기는 `entities()` 목록에는 내가 빠져 있으므로 거기서 찾지 말 것.
pub fn self_id() -> Option<i32> {
    let id = unsafe { sys::self_id() };
    (id != -1).then_some(id)
}

/// (sbwengine 9차) 엔티티 상자 — 정품 `Entity.getEntityBoundingBox` (폭 `w`·키 `h` = setSize 값, 슬라임 크기·어린 동물 그대로).
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Aabb {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

impl Aabb {
    /// 폭 (x 길이 = z 길이)
    pub fn w(&self) -> f64 {
        self.max[0] - self.min[0]
    }
    /// 키
    pub fn h(&self) -> f64 {
        self.max[1] - self.min[1]
    }
}

/// (sbwengine 9차) 엔티티 `id` 의 상자. `interp = false` 면 정품 getEntityBoundingBox 그대로(지금 틱 자리 — 정품 getMouseOver 가 쓰는 것),
/// `true` 면 이번 프레임 보간 자리(그려지는 자리, [`crate::cam::frame`] 의 partial)로 옮긴 것. 없거나 나 자신이면 `None`.
/// ```ignore
/// if let Some(b) = ents::bbox(eid, true) { hud 에 b.min..b.max 를 투영해 상자 그리기 }
/// ```
pub fn bbox(id: i32, interp: bool) -> Option<Aabb> {
    let mut b = [0u8; 48];
    if unsafe { sys::entity_box(id, interp as i32, b.as_mut_ptr() as u32) } != 0 {
        return None;
    }
    let f = |i: usize| f64::from_le_bytes(b[i * 8..i * 8 + 8].try_into().unwrap());
    Some(Aabb { min: [f(0), f(1), f(2)], max: [f(3), f(4), f(5)] })
}

/// (sbwengine 9차) [`pick`] 깃발.
pub mod pick {
    /// 블록(선택 상자)에서 멈춘다 — 엔티티는 그보다 가까울 때만, 엔티티가 없으면 블록이 답 (`Pick::kind == 1`).
    /// 원본 1.20 TraceTool.findLookingEntity 의 `entity.pick` 먼저 재기와 같은 뜻.
    pub const BLOCKS: i32 = 1;
    /// 내가 탄 엔티티는 아예 뺀다 (원본 `entity.vehicle !== it`). 없으면 정품 1.8.9: 눈이 그 상자 안일 때만 거리 0 으로.
    pub const SKIP_VEHICLE: i32 = 2;
    /// 상자를 키우지 않는다 (1.20 getPickRadius 0). 없으면 정품 1.8.9 getCollisionBorderSize (0.1 · 큰 화염구 1.0).
    pub const NO_BORDER: i32 = 4;
    /// 상자를 이번 프레임 보간 자리로 (없으면 정품 getMouseOver 처럼 지금 틱 자리).
    pub const INTERP: i32 = 8;
    /// ---- ek1206 (EK-07) ---- [`Pick::Block`] 의 `face` 를 모름 (면을 안 주는 옛 호스트)
    pub const FACE_UNKNOWN: u8 = 255;
}

/// (sbwengine 9차) [`pick`] 결과.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pick {
    /// 거리 안에 아무것도 없음
    None,
    /// 블록 ([`pick::BLOCKS`] 일 때만) — 거리·맞은 점·맞은 면.
    /// `face` = 정품 `MovingObjectPosition.sideHit` (EnumFacing: 0 아래·1 위·2 북(-z)·3 남(+z)·4 서(-x)·5 동(+x), 서버 USE 훅의 면과 같은 번호).
    /// 면을 못 주는 옛 호스트(0.46.17 까지)면 [`pick::FACE_UNKNOWN`].
    Block { dist: f64, hit: [f64; 3], face: u8 },
    /// 엔티티 — eid·거리(눈이 상자 안이면 0)·맞은 점
    Entity { eid: i32, dist: f64, hit: [f64; 3] },
}

impl Pick {
    /// 엔티티면 (eid, 거리)
    pub fn entity(&self) -> Option<(i32, f64)> {
        match *self {
            Pick::Entity { eid, dist, .. } => Some((eid, dist)),
            _ => None,
        }
    }
    /// ---- ek1206 (EK-07) ---- 블록이면 맞은 면 (0..5, 모르면 `None`)
    pub fn face(&self) -> Option<u8> {
        match *self {
            Pick::Block { face, .. } if face <= 5 => Some(face),
            _ => None,
        }
    }
    /// 블록이든 엔티티든 맞은 거리
    pub fn dist(&self) -> Option<f64> {
        match *self {
            Pick::None => None,
            Pick::Block { dist, .. } | Pick::Entity { dist, .. } => Some(dist),
        }
    }
}

/// (sbwengine 9차) 레이 `origin + dir·t` (0 ≤ t ≤ `range`, 1024 까지) → 첫 엔티티. 정품 EntityRenderer.getMouseOver 의 엔티티 갈래:
/// 고를 수 있는 것(canBeCollidedWith: 산 것·보트·마인카트·TNT·떨어지는 블록·갑옷 거치대 …)의 상자.expand(테두리) 와 교차, 눈이 상자 안이면 0.
/// 나 자신은 늘 뺀다. 리치(3·4.5·6) 제한은 없다 — 거리는 `range`. 깃발 [`pick`]. 잘못된 값이면 `Pick::None`.
pub fn pick(origin: [f64; 3], dir: [f64; 3], range: f64, flags: i32) -> Pick {
    let mut b = [0u8; 40];
    let k = unsafe { sys::pick(origin[0], origin[1], origin[2], dir[0], dir[1], dir[2], range, flags, b.as_mut_ptr() as u32) };
    let f = |i: usize| f64::from_le_bytes(b[i..i + 8].try_into().unwrap());
    let hit = [f(16), f(24), f(32)];
    match k {
        1 => Pick::Block {
            dist: f(8),
            hit,
            face: match i32::from_le_bytes(b[4..8].try_into().unwrap()) {
                f @ 0..=5 => f as u8,
                _ => pick::FACE_UNKNOWN,
            },
        },
        2 => Pick::Entity { eid: i32::from_le_bytes(b[4..8].try_into().unwrap()), dist: f(8), hit },
        _ => Pick::None,
    }
}

/// (sbwengine 9차) 이번 프레임 눈·시선으로 [`pick`] — 정품 getMouseOver 의 getPositionEyes(partial)·getLook(partial) 자리
/// ([`crate::cam::frame`] 의 `eye`·`yaw`·`pitch`, 시선 = 정품 getVectorForRotation). [`crate::Mod::world`]·hud 안에서.
/// ```ignore
/// // 원본 LandVehicleHud 거리계: 블록이든 엔티티든 시선 끝까지, 내 탈것은 빼고
/// let d = ents::pick_look(512.0, ents::pick::BLOCKS | ents::pick::SKIP_VEHICLE).dist();
/// // 원본 총 조준점 적중 표시: 엔티티를 보고 있나
/// let aiming_at = ents::pick_look(64.0, ents::pick::BLOCKS).entity();
/// ```
pub fn pick_look(range: f64, flags: i32) -> Pick {
    let f = crate::cam::frame();
    pick(f.eye, look_vec(f.yaw, f.pitch), range, flags)
}

/// 정품 Entity.getVectorForRotation (pk.f): yaw·pitch(도) → 시선 단위 벡터 (MathHelper 표 sin·cos 그대로)
pub fn look_vec(yaw: f32, pitch: f32) -> [f64; 3] {
    use crate::pose::{cos, sin};
    let r = 0.017453292f32;
    let f = cos(-yaw * r - core::f32::consts::PI);
    let f1 = sin(-yaw * r - core::f32::consts::PI);
    let f2 = -cos(-pitch * r);
    let f3 = sin(-pitch * r);
    [(f1 * f2) as f64, f3 as f64, (f * f2) as f64]
}
