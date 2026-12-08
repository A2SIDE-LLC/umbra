//! (v6 `gameplay`) 일반 입력 원시 기능 — import 모듈 `mc_input` (docs/lanes/brmod.md, 호스트 src/mods/input.rs).
//!
//! 매니페스트 `groups` 에 `"gameplay"` 를 적어야 링크되고, 서버가 gameplay 를 허락한 접속(싱글 포함)에서만 모드가 켜진다.
//! 패킷을 보내는 함수는 없다. 게임은 사람이 키·마우스를 쓴 것과 같은 자리에 넣는다:
//! 키 = 키 설정의 그 키를 누르고 있음 · 단추 = 마우스 누름/뗌 사건 · 시선 = 마우스로 돌린 것처럼 · 핫바 = 숫자 키.
//!
//! 언제 넣나: 게임은 틱마다 정품 마우스 처리 바로 앞에 [`crate::Mod::input`] 을 부른다 ([`crate::sub::INPUT`] 구독).
//! 그 안에서 부른 것이 그 틱에 들어간다 (다른 때 부른 것은 다음 입력 자리에). 키는 뗄 때까지 눌린 채다.
//! 사람다움(반응·떨림·감도 단위)은 모드가 한다 — [`State::mouse_step`] 이 감도 한 칸의 각이다.
use alloc::vec::Vec;

#[cfg_attr(target_arch = "wasm32", link(wasm_import_module = "mc_input"))]
extern "C" {
    #[link_name = "available"]
    fn i_available() -> i32;
    #[link_name = "key"]
    fn i_key(which: i32, down: i32) -> i32;
    #[link_name = "mouse"]
    fn i_mouse(button: i32, down: i32) -> i32;
    #[link_name = "look"]
    fn i_look(yaw: f32, pitch: f32) -> i32;
    #[link_name = "hotbar"]
    fn i_hotbar(slot: i32) -> i32;
    #[link_name = "release_all"]
    fn i_release_all();
    #[link_name = "state"]
    fn i_state(out: u32, out_len: u32) -> i32;
    #[link_name = "ents"]
    fn i_ents(out: u32, out_len: u32) -> i32;
}

/// 키 번호 ([`key`])
pub const FORWARD: u32 = 0;
pub const BACK: u32 = 1;
pub const LEFT: u32 = 2;
pub const RIGHT: u32 = 3;
pub const JUMP: u32 = 4;
pub const SNEAK: u32 = 5;
pub const SPRINT: u32 = 6;
/// 인벤토리 키를 한 번 ([`key`] 에 `down = true` 로): 화면이 없으면 서바이벌 인벤토리를 열고, 그 창이 열려 있으면 닫는다.
/// 이 번호를 모르는 예전 게임은 `key` 가 false 를 돌려준다 ([`flag::INV_INPUT`] 으로도 안다)
pub const INVENTORY: u32 = 7;
/// 인벤토리 창의 칸 위에 커서: `key(HOVER + 칸, true)` (칸 = 창 0 번호 0..=44 — 9..=35 가방 · 36..=44 핫바).
/// 같은 입력 자리에 [`hotbar`] 를 부르면 「그 칸 위에서 숫자 키」 = 그 칸과 핫바 칸을 맞바꾼다 (인벤토리 창이 열려 있을 때만)
pub const HOVER: u32 = 64;
/// 서버 상자 창(상점 NPC 창 등)의 칸 위에 커서: `key(WIN_SLOT + 칸, true)` (칸 = 그 창 번호 0..=89).
/// 같은 입력 자리의 마우스 누름이 그 칸을 그 단추로 한 번 누른다 — [`window_click`]. 개발 빌드에서만 ([`flag::WIN_INPUT`])
pub const WIN_SLOT: u32 = 128;
/// 마우스 단추 ([`mouse`])
pub const BUTTON_LEFT: u32 = 0;
pub const BUTTON_RIGHT: u32 = 1;

pub fn available() -> bool {
    unsafe { i_available() == 1 }
}

/// 이동 키 누르고 있음 / 뗌
pub fn key(which: u32, down: bool) -> bool {
    unsafe { i_key(which as i32, down as i32) == 1 }
}

/// 마우스 단추 누름 / 뗌 사건 (한 입력 자리에 8개까지)
pub fn mouse(button: u32, down: bool) -> bool {
    unsafe { i_mouse(button as i32, down as i32) == 1 }
}

/// 시선 (정품 부호·도: yaw 0 = 남(+Z)·90 = 서(-X), pitch 양수 = 아래)
pub fn look(yaw: f32, pitch: f32) -> bool {
    unsafe { i_look(yaw, pitch) == 1 }
}

/// 핫바 칸 (0..=8) 숫자 키를 한 번
pub fn hotbar(slot: u32) -> bool {
    unsafe { i_hotbar(slot as i32) == 1 }
}

/// 열린 서버 상자 창의 `slot` 칸을 `button`(0 왼·1 오른)으로 한 번 누른다 (사람이 그 칸을 누른 것과 같은 길 — 입력 자리 한 번에 한 칸).
/// 커서에 든 것이 있으면 게임이 무시한다. 상자 창이 아니거나 개발 빌드가 아니면 false ([`flag::CHEST`] · [`flag::WIN_INPUT`] 으로 미리 안다)
pub fn window_click(slot: u32, button: u32) -> bool {
    key(WIN_SLOT + slot, true) && mouse(button, true) && mouse(button, false)
}

/// 모드가 누른 키·단추를 모두 뗀다
pub fn release_all() {
    unsafe { i_release_all() }
}

/// 플레이어 입력 상태 (호스트 `InputStateV1` 과 같은 칸)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    pub pos: [f64; 3],
    pub vel: [f64; 3],
    pub bb_min: [f64; 3],
    pub bb_max: [f64; 3],
    /// 지난 틱 물리의 yaw/pitch · 지금 시선
    pub yaw: f32,
    pub pitch: f32,
    pub look_yaw: f32,
    pub look_pitch: f32,
    pub flags: u32,
    pub fall_distance: f32,
    pub jump_movement_factor: f32,
    pub fly_speed: f32,
    pub walk_speed: f32,
    pub step_height: f32,
    pub width: f32,
    pub height: f32,
    pub mi_strafe: f32,
    pub mi_forward: f32,
    pub caps_speed: f32,
    pub caps_jump: f32,
    pub jump_ticks: i32,
    pub food: i32,
    pub jump_amp: i32,
    pub depth_strider: i32,
    pub sprint_toggle_timer: i32,
    pub sprinting_ticks_left: i32,
    /// 서버에 마지막으로 보낸 발 위치
    pub sent_pos: [f64; 3],
    /// 마우스 한 칸이 도는 각(도)
    pub mouse_step: f32,
    pub reach: f32,
    pub held_slot: i32,
    pub held_count: i32,
    pub hotbar_blocks: i32,
    pub gamemode: i32,
    pub hotbar_block_mask: u16,
    pub ticks: u64,
    /// 서버 이동 속도 수정자 (UUID, 양, 연산)
    pub mods: Vec<(u128, f64, u8)>,
}

/// [`State::flags`] 비트
pub mod flag {
    pub const ON_GROUND: u32 = 1 << 0;
    pub const COLLIDED_H: u32 = 1 << 1;
    pub const COLLIDED_V: u32 = 1 << 2;
    pub const SNEAKING: u32 = 1 << 3;
    pub const SPRINTING: u32 = 1 << 4;
    pub const FLYING: u32 = 1 << 5;
    pub const CAN_FLY: u32 = 1 << 6;
    pub const SPECTATOR: u32 = 1 << 7;
    pub const IN_WATER: u32 = 1 << 8;
    pub const IN_LAVA: u32 = 1 << 9;
    pub const ON_LADDER: u32 = 1 << 10;
    pub const IN_WEB: u32 = 1 << 11;
    pub const BLIND: u32 = 1 << 12;
    pub const DEAD: u32 = 1 << 13;
    pub const MI_JUMP: u32 = 1 << 14;
    pub const MI_SNEAK: u32 = 1 << 15;
    pub const SENT_SNEAK: u32 = 1 << 16;
    /// 화면·채팅이 열려 있다 (게임은 이때 입력을 넣지 않는다)
    pub const SCREEN: u32 = 1 << 17;
    pub const HOLD_BLOCK: u32 = 1 << 18;
    pub const IN_WORLD: u32 = 1 << 19;
    /// 서바이벌 인벤토리 창이 열려 있다 — 이때는 [`super::INVENTORY`](닫기)와 [`super::HOVER`] + `hotbar` 만 먹는다
    pub const INVENTORY: u32 = 1 << 20;
    /// 이 게임은 인벤토리 입력([`super::INVENTORY`] · [`super::HOVER`])을 받는다 (예전 게임에서는 늘 0)
    pub const INV_INPUT: u32 = 1 << 21;
    /// 서버 상자 창(상점 등)이 열려 있다
    pub const CHEST: u32 = 1 << 22;
    /// 이 게임은 상자 창 칸 누름([`super::window_click`])을 받는다 (개발 빌드에서만 1)
    pub const WIN_INPUT: u32 = 1 << 23;
}

pub const STATE_FIXED: usize = 248;

impl State {
    pub fn has(&self, f: u32) -> bool {
        self.flags & f != 0
    }

    pub fn from_bytes(b: &[u8]) -> Option<State> {
        if b.len() < STATE_FIXED || u32::from_le_bytes([b[0], b[1], b[2], b[3]]) != 1 {
            return None;
        }
        let f64_at = |o: usize| f64::from_le_bytes(b[o..o + 8].try_into().unwrap());
        let f32_at = |o: usize| f32::from_le_bytes(b[o..o + 4].try_into().unwrap());
        let i32_at = |o: usize| i32::from_le_bytes(b[o..o + 4].try_into().unwrap());
        let v3 = |o: usize| [f64_at(o), f64_at(o + 8), f64_at(o + 16)];
        let n = u16::from_le_bytes([b[238], b[239]]) as usize;
        let mut mods = Vec::new();
        for i in 0..n.min(32) {
            let o = STATE_FIXED + i * 25;
            let e = b.get(o..o + 25)?;
            mods.push((u128::from_le_bytes(e[0..16].try_into().ok()?), f64::from_le_bytes(e[16..24].try_into().ok()?), e[24]));
        }
        Some(State {
            pos: v3(4),
            vel: v3(28),
            bb_min: v3(52),
            bb_max: v3(76),
            yaw: f32_at(100),
            pitch: f32_at(104),
            look_yaw: f32_at(108),
            look_pitch: f32_at(112),
            flags: u32::from_le_bytes(b[116..120].try_into().ok()?),
            fall_distance: f32_at(120),
            jump_movement_factor: f32_at(124),
            fly_speed: f32_at(128),
            walk_speed: f32_at(132),
            step_height: f32_at(136),
            width: f32_at(140),
            height: f32_at(144),
            mi_strafe: f32_at(148),
            mi_forward: f32_at(152),
            caps_speed: f32_at(156),
            caps_jump: f32_at(160),
            jump_ticks: i32_at(164),
            food: i32_at(168),
            jump_amp: i32_at(172),
            depth_strider: i32_at(176),
            sprint_toggle_timer: i32_at(180),
            sprinting_ticks_left: i32_at(184),
            sent_pos: v3(188),
            mouse_step: f32_at(212),
            reach: f32_at(216),
            held_slot: i32_at(220),
            held_count: i32_at(224),
            hotbar_blocks: i32_at(228),
            gamemode: i32_at(232),
            hotbar_block_mask: u16::from_le_bytes([b[236], b[237]]),
            ticks: u64::from_le_bytes(b[240..248].try_into().ok()?),
            mods,
        })
    }
}

/// 지금 상태 (게임 밖·아직 안 들어갔으면 None)
pub fn state() -> Option<State> {
    let b = crate::rt::read_out(STATE_FIXED + 25 * 4, |p, l| unsafe { i_state(p, l) })?;
    State::from_bytes(&b)
}

// ---- pvpmod ---- 입력 자리의 둘레 엔티티 (호스트 src/mods/input_ents.rs `EntsV1`)

/// 엔티티 하나 ([`ents`]). 값은 클라이언트가 그리는 데 쓰는 것뿐이다 (서버만 아는 값은 없다)
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ent {
    pub id: i32,
    /// 플레이어 = [`Ent::PLAYER`], 몹 = 스폰 타입, 물체 = `0x8000 | 타입` ([`crate::EntityV2`] 와 같다)
    pub kind: u16,
    /// [`eflag`] 비트
    pub flags: u16,
    /// 발 위치 (정품 조준 판정이 재는 지금 위치 — 그리기용 보간 위치가 아님)
    pub pos: [f64; 3],
    /// 고르는 상자 (테두리 0.1 을 더하기 전)
    pub bb_min: [f64; 3],
    pub bb_max: [f64; 3],
    /// 정품 부호·도 (yaw 0 = 남)
    pub yaw: f32,
    pub pitch: f32,
    /// hurtTime: 맞으면 10, 틱마다 1 씩 준다 (빨갛게 깜빡이는 시간)
    pub hurt: i16,
    /// 손에 든 아이템 id (없으면 0)
    pub held: i16,
    /// 메타로 받은 체력 (서버가 안 주면 1.0, 물체는 -1)
    pub health: f32,
}

/// [`Ent::flags`] 비트
pub mod eflag {
    pub const ON_GROUND: u16 = 1 << 0;
    pub const SNEAKING: u16 = 1 << 1;
    pub const SPRINTING: u16 = 1 << 2;
    pub const INVISIBLE: u16 = 1 << 3;
    /// 아이템 사용 중 (칼이면 막기)
    pub const USING_ITEM: u16 = 1 << 4;
    /// 팔 휘두르는 중
    pub const SWINGING: u16 = 1 << 5;
    pub const BURNING: u16 = 1 << 6;
    /// 죽는 중
    pub const DEAD: u16 = 1 << 7;
    /// 플레이어·몹
    pub const LIVING: u16 = 1 << 8;
    /// 조준선으로 고를 수 있다 (정품 canBeCollidedWith)
    pub const PICKABLE: u16 = 1 << 9;
}

impl Ent {
    pub const SIZE: usize = 96;
    pub const PLAYER: u16 = 0xFFFF;

    pub fn has(&self, f: u16) -> bool {
        self.flags & f != 0
    }
    pub fn is_player(&self) -> bool {
        self.kind == Self::PLAYER
    }

    pub fn from_bytes(b: &[u8]) -> Option<Ent> {
        let b = b.get(..Self::SIZE)?;
        let f64_at = |o: usize| f64::from_le_bytes(b[o..o + 8].try_into().unwrap());
        let f32_at = |o: usize| f32::from_le_bytes(b[o..o + 4].try_into().unwrap());
        let i16_at = |o: usize| i16::from_le_bytes([b[o], b[o + 1]]);
        let v3 = |o: usize| [f64_at(o), f64_at(o + 8), f64_at(o + 16)];
        Some(Ent {
            id: i32::from_le_bytes(b[0..4].try_into().ok()?),
            kind: i16_at(4) as u16,
            flags: i16_at(6) as u16,
            pos: v3(8),
            bb_min: v3(32),
            bb_max: v3(56),
            yaw: f32_at(80),
            pitch: f32_at(84),
            hurt: i16_at(88),
            held: i16_at(90),
            health: f32_at(92),
        })
    }
}

/// 입력 자리에서 본 둘레 ([`ents`])
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ents {
    /// 내가 아이템을 쓰는 중 (정품은 이때 왼클릭을 받지 않는다)
    pub using_item: bool,
    /// 내가 불타는 중 (이 칸을 모르는 옛 게임은 늘 false)
    pub burning: bool,
    /// 내 hurtTime (맞으면 10)
    pub hurt_time: i32,
    pub health: f32,
    /// 가까운 순, 32개까지, 나는 빠진다
    pub ents: Vec<Ent>,
}

pub const ENTS_HEAD: usize = 16;

impl Ents {
    pub fn from_bytes(b: &[u8]) -> Option<Ents> {
        if b.len() < ENTS_HEAD || u32::from_le_bytes([b[0], b[1], b[2], b[3]]) != 1 {
            return None;
        }
        let n = u16::from_le_bytes([b[4], b[5]]) as usize;
        let mut ents = Vec::with_capacity(n);
        for i in 0..n {
            ents.push(Ent::from_bytes(b.get(ENTS_HEAD + i * Ent::SIZE..)?)?);
        }
        Some(Ents {
            using_item: u16::from_le_bytes([b[6], b[7]]) & 1 != 0,
            burning: u16::from_le_bytes([b[6], b[7]]) & 2 != 0,
            hurt_time: i32::from_le_bytes(b[8..12].try_into().ok()?),
            health: f32::from_le_bytes(b[12..16].try_into().ok()?),
            ents,
        })
    }
}

/// 이번 입력 자리의 둘레 엔티티 (게임 밖·아직 한 번도 입력 자리가 없었으면 None).
/// [`crate::Mod::input`] 안에서 부르면 그 틱 조준 판정이 볼 값과 같다.
pub fn ents() -> Option<Ents> {
    let b = crate::rt::read_out(ENTS_HEAD + Ent::SIZE * 8, |p, l| unsafe { i_ents(p, l) })?;
    Ents::from_bytes(&b)
}

#[cfg(test)]
mod ents_tests {
    use super::*;

    #[test]
    fn 호스트_바이트와_같은_자리() {
        let mut b = alloc::vec![0u8; ENTS_HEAD + Ent::SIZE];
        b[0..4].copy_from_slice(&1u32.to_le_bytes());
        b[4..6].copy_from_slice(&1u16.to_le_bytes());
        b[6..8].copy_from_slice(&1u16.to_le_bytes());
        b[8..12].copy_from_slice(&9i32.to_le_bytes());
        b[12..16].copy_from_slice(&17.5f32.to_le_bytes());
        let r = &mut b[ENTS_HEAD..];
        r[0..4].copy_from_slice(&41i32.to_le_bytes());
        r[4..6].copy_from_slice(&0xFFFFu16.to_le_bytes());
        r[6..8].copy_from_slice(&(eflag::SPRINTING | eflag::SWINGING | eflag::PICKABLE).to_le_bytes());
        r[8..16].copy_from_slice(&10.5f64.to_le_bytes());
        r[24..32].copy_from_slice(&(-3.25f64).to_le_bytes());
        r[32..40].copy_from_slice(&10.2f64.to_le_bytes());
        r[64..72].copy_from_slice(&65.8f64.to_le_bytes());
        r[80..84].copy_from_slice(&(-171.5f32).to_le_bytes());
        r[84..88].copy_from_slice(&12.25f32.to_le_bytes());
        r[88..90].copy_from_slice(&7i16.to_le_bytes());
        r[90..92].copy_from_slice(&276i16.to_le_bytes());
        r[92..96].copy_from_slice(&14.5f32.to_le_bytes());
        let e = Ents::from_bytes(&b).unwrap();
        assert!(e.using_item && e.hurt_time == 9 && e.health == 17.5 && e.ents.len() == 1);
        let t = e.ents[0];
        assert!(t.is_player() && t.has(eflag::SWINGING) && !t.has(eflag::ON_GROUND));
        assert_eq!((t.id, t.pos, t.bb_min[0], t.bb_max[1]), (41, [10.5, 0.0, -3.25], 10.2, 65.8));
        assert_eq!((t.yaw, t.pitch, t.hurt, t.held, t.health), (-171.5, 12.25, 7, 276, 14.5));
        // 잘린 것은 읽지 않는다
        assert_eq!(Ents::from_bytes(&b[..b.len() - 1]), None);
    }
}
