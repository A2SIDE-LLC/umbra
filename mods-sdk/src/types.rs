use core::mem::size_of;

/// 내 플레이어 (64바이트, 리틀엔디언 고정 레이아웃).
///
/// | 오프셋 | 필드 |
/// |---|---|
/// | 0,8,16 | x,y,z f64 |
/// | 24,28 | yaw,pitch f32 |
/// | 32,36 | health,max_health f32 |
/// | 40 | food i32 |
/// | 44 | xp_level i32 |
/// | 48 | xp_progress f32 |
/// | 52..56 | gamemode,on_ground,sprinting,sneaking u8 |
/// | 56 | held_item_id i16 |
/// | 58 | held_slot u8 (0.5.2 — 든 핫바 칸 0..8) |
/// | 59 | ext u8 (0.5.2 — 비트 0 [`PlayerV1::HELD_EXT`] = 58·60 이 채워짐. 옛 게임은 0) |
/// | 60 | held_damage i16 (0.5.2 — 든 아이템 손상값, 빈 손 0) |
/// | 62..64 | 패딩 |
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct PlayerV1 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub pitch: f32,
    pub health: f32,
    pub max_health: f32,
    pub food: i32,
    pub xp_level: i32,
    pub xp_progress: f32,
    pub gamemode: u8,
    pub on_ground: u8,
    pub sprinting: u8,
    pub sneaking: u8,
    pub held_item_id: i16,
    /// (0.5.2 rtmgaps) 든 핫바 칸 0..8 — [`PlayerV1::held`] 로 읽을 것 (옛 게임은 늘 0)
    pub held_slot: u8,
    /// (0.5.2 rtmgaps) 깃발 비트 0 = held_slot·held_damage 가 채워졌다
    pub ext: u8,
    /// (0.5.2 rtmgaps) 든 아이템 손상값(종류)
    pub held_damage: i16,
    pub _pad: [u8; 2],
}
const _: () = assert!(size_of::<PlayerV1>() == 64);

impl PlayerV1 {
    /// `ext` 비트: 든 칸·손상값이 채워졌다
    pub const HELD_EXT: u8 = 1;

    /// (0.5.2 rtmgaps) 든 핫바 칸(0..8)과 든 아이템 손상값 — 권한 묶음 없이 (`mc_input` 의 `held_slot` 대신).
    /// 옛 게임(이 칸을 안 채움)이면 None — import 가 아니라 예전 패딩 바이트라 옛 게임에서도 모드 로드는 그대로다
    pub fn held(&self) -> Option<(u8, i16)> {
        (self.ext & Self::HELD_EXT != 0).then_some((self.held_slot, self.held_damage))
    }
}

/// 클라 상태 (32바이트, 리틀엔디언 고정 레이아웃).
///
/// | 오프셋 | 필드 | 뜻 |
/// |---|---|---|
/// | 0 | fps u32 | 최근 1초 평균 FPS |
/// | 4 | cps_left u32 | 최근 1초 왼클릭 수 |
/// | 8 | cps_right u32 | 최근 1초 오른클릭 수 |
/// | 12 | ping_ms i32 | 서버 핑 ms, 모르면 -1 |
/// | 16 | gui_scale u32 | GUI 배율 (정수, 1..=) |
/// | 20 | server_addr_len u32 | 서버 주소 UTF-8 바이트 수 (싱글/미접속 0) |
/// | 24 | flags u32 | bit0 월드 안, bit1 GUI 화면 열림, bit2 멀티플레이, bit3 HUD 배치 편집 중 (`FLAG_HUD_EDIT`), bit4 3인칭 (`FLAG_THIRD_PERSON`) |
/// | 28 | _reserved u32 | 0 |
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct ClientV1 {
    pub fps: u32,
    pub cps_left: u32,
    pub cps_right: u32,
    pub ping_ms: i32,
    pub gui_scale: u32,
    pub server_addr_len: u32,
    pub flags: u32,
    pub _reserved: u32,
}
const _: () = assert!(size_of::<ClientV1>() == 32);

impl ClientV1 {
    pub const FLAG_IN_WORLD: u32 = 1;
    pub const FLAG_GUI_OPEN: u32 = 2;
    pub const FLAG_MULTIPLAYER: u32 = 4;
    /// HUD 배치 편집기가 열려 있다 — 평소 숨기는 HUD 도 이때는 그려야 편집기에 요소로 보인다
    pub const FLAG_HUD_EDIT: u32 = 8;
    /// ---- RTM-B ---- 3인칭 시점
    pub const FLAG_THIRD_PERSON: u32 = 16;
    /// (engcli) F1 로 GUI 를 숨겼다 (정품 `gameSettings.hideGUI`)
    pub const FLAG_HIDE_GUI: u32 = 32;
    pub fn in_world(&self) -> bool {
        self.flags & Self::FLAG_IN_WORLD != 0
    }
    pub fn gui_open(&self) -> bool {
        self.flags & Self::FLAG_GUI_OPEN != 0
    }
    pub fn multiplayer(&self) -> bool {
        self.flags & Self::FLAG_MULTIPLAYER != 0
    }
    pub fn hud_editing(&self) -> bool {
        self.flags & Self::FLAG_HUD_EDIT != 0
    }
    /// ---- RTM-B ---- 3인칭인가
    pub fn third_person(&self) -> bool {
        self.flags & Self::FLAG_THIRD_PERSON != 0
    }
    /// (engcli) F1 GUI 숨김인가 (정품 `gameSettings.hideGUI`). 정품 `EntityRenderer.renderHand` 는 이때 1인칭 손·든 아이템을 안 그린다 —
    /// 모드가 `draw3` 로 직접 그리는 1인칭 총·든 폭약도 이게 true 면 그리지 말 것. (`draw3::flag::VIEW` 를 붙인 그리기와 `draw3::arm` 은 엔진이 알아서 뺀다.)
    /// 화면(GUI)이 열려 있어도 F1 상태 그대로 돌려준다. 옛 엔진은 늘 false
    pub fn hide_gui(&self) -> bool {
        self.flags & Self::FLAG_HIDE_GUI != 0
    }
}

// ---- ABI v2 (docs/lanes/mods-v2-abi.md §1). 오프셋이 정렬과 안 맞는 것(EffectV2 의 i32 @2,
// EntityV2 52B)이 있어서 repr(C) 로 겹치지 않고 바이트에서 직접 읽는다.

fn le16(b: &[u8], o: usize) -> [u8; 2] {
    [b[o], b[o + 1]]
}
fn le32(b: &[u8], o: usize) -> [u8; 4] {
    [b[o], b[o + 1], b[o + 2], b[o + 3]]
}
fn le64(b: &[u8], o: usize) -> [u8; 8] {
    let mut a = [0u8; 8];
    a.copy_from_slice(&b[o..o + 8]);
    a
}

/// 아이템 한 칸 (8바이트). 빈 칸은 id=0, count=0.
///
/// | 0 i16 id | 2 u8 count | 3 u8 ench | 4 i16 damage | 6 i16 max_damage |
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ItemV2 {
    pub id: i16,
    pub count: u8,
    /// 인첸트 있음
    pub ench: bool,
    /// 내구도(손상값) / 메타
    pub damage: i16,
    /// 최대 내구도 (모르거나 내구도 없는 아이템이면 0)
    pub max_damage: i16,
}

impl ItemV2 {
    pub const SIZE: usize = 8;

    pub fn from_bytes(b: &[u8]) -> Self {
        ItemV2 {
            id: i16::from_le_bytes(le16(b, 0)),
            count: b[2],
            ench: b[3] != 0,
            damage: i16::from_le_bytes(le16(b, 4)),
            max_damage: i16::from_le_bytes(le16(b, 6)),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.id == 0 || self.count == 0
    }
}

/// 물약 효과 하나 (8바이트).
///
/// | 0 u8 id | 1 u8 amplifier | 2 i32 duration_ticks | 6 u8 ambient | 7 u8 particles |
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EffectV2 {
    pub id: u8,
    /// 0 = I 단계
    pub amplifier: u8,
    pub duration_ticks: i32,
    pub ambient: bool,
    pub particles: bool,
}

impl EffectV2 {
    pub const SIZE: usize = 8;

    pub fn from_bytes(b: &[u8]) -> Self {
        EffectV2 {
            id: b[0],
            amplifier: b[1],
            duration_ticks: i32::from_le_bytes(le32(b, 2)),
            ambient: b[6] != 0,
            particles: b[7] != 0,
        }
    }
}

/// 엔티티 하나 (52바이트).
///
/// | 0 i32 id | 4 u16 kind | 6 u16 flags | 8,16,24 f64 x,y,z | 32,36,40 f32 yaw,pitch,head_yaw |
/// | 44 f32 health | 48 f32 max_health |
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EntityV2 {
    pub id: i32,
    /// 플레이어 = [`EntityV2::PLAYER`], 몹 = 스폰 타입, 물체 = `0x8000 | 타입`
    pub kind: u16,
    /// `FLAG_*` 비트
    pub flags: u16,
    pub x: f64,
    /// 발 높이
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub pitch: f32,
    pub head_yaw: f32,
    /// 모르면 -1
    pub health: f32,
    /// 모르면 -1
    pub max_health: f32,
}

impl EntityV2 {
    pub const SIZE: usize = 52;
    pub const PLAYER: u16 = 0xFFFF;
    pub const OBJECT_BIT: u16 = 0x8000;
    pub const FLAG_BURNING: u16 = 1 << 0;
    pub const FLAG_SNEAKING: u16 = 1 << 1;
    pub const FLAG_SPRINTING: u16 = 1 << 2;
    pub const FLAG_INVISIBLE: u16 = 1 << 3;
    pub const FLAG_ON_GROUND: u16 = 1 << 4;

    pub fn from_bytes(b: &[u8]) -> Self {
        let f = |o| f32::from_le_bytes(le32(b, o));
        EntityV2 {
            id: i32::from_le_bytes(le32(b, 0)),
            kind: u16::from_le_bytes(le16(b, 4)),
            flags: u16::from_le_bytes(le16(b, 6)),
            x: f64::from_le_bytes(le64(b, 8)),
            y: f64::from_le_bytes(le64(b, 16)),
            z: f64::from_le_bytes(le64(b, 24)),
            yaw: f(32),
            pitch: f(36),
            head_yaw: f(40),
            health: f(44),
            max_health: f(48),
        }
    }

    pub fn is_player(&self) -> bool {
        self.kind == Self::PLAYER
    }
    /// 몹(살아 있는 것). 플레이어는 아님.
    pub fn is_mob(&self) -> bool {
        self.kind != Self::PLAYER && self.kind & Self::OBJECT_BIT == 0
    }
    pub fn has(&self, flag: u16) -> bool {
        self.flags & flag != 0
    }
}

#[cfg(test)]
mod v2_tests {
    use super::*;

    #[test]
    fn 바이트_오프셋이_abi_표와_같다() {
        let mut b = [0u8; 8];
        b[0..2].copy_from_slice(&276i16.to_le_bytes());
        b[2] = 1;
        b[3] = 1;
        b[4..6].copy_from_slice(&12i16.to_le_bytes());
        b[6..8].copy_from_slice(&1561i16.to_le_bytes());
        assert_eq!(ItemV2::from_bytes(&b), ItemV2 { id: 276, count: 1, ench: true, damage: 12, max_damage: 1561 });

        let mut e = [0u8; 8];
        e[0] = 1;
        e[1] = 2;
        e[2..6].copy_from_slice(&3600i32.to_le_bytes());
        e[6] = 0;
        e[7] = 1;
        assert_eq!(EffectV2::from_bytes(&e), EffectV2 { id: 1, amplifier: 2, duration_ticks: 3600, ambient: false, particles: true });

        let mut n = [0u8; 52];
        n[0..4].copy_from_slice(&42i32.to_le_bytes());
        n[4..6].copy_from_slice(&0xFFFFu16.to_le_bytes());
        n[6..8].copy_from_slice(&(EntityV2::FLAG_SNEAKING | EntityV2::FLAG_ON_GROUND).to_le_bytes());
        for (o, v) in [(8, 1.5f64), (16, 64.0), (24, -3.25)] {
            n[o..o + 8].copy_from_slice(&v.to_le_bytes());
        }
        for (o, v) in [(32, 90f32), (36, -10.0), (40, 95.0), (44, 17.0), (48, 20.0)] {
            n[o..o + 4].copy_from_slice(&v.to_le_bytes());
        }
        let ent = EntityV2::from_bytes(&n);
        assert_eq!((ent.id, ent.x, ent.y, ent.z), (42, 1.5, 64.0, -3.25));
        assert_eq!((ent.yaw, ent.pitch, ent.head_yaw, ent.health, ent.max_health), (90.0, -10.0, 95.0, 17.0, 20.0));
        assert!(ent.is_player() && !ent.is_mob());
        assert!(ent.has(EntityV2::FLAG_SNEAKING) && !ent.has(EntityV2::FLAG_BURNING));
    }
}
