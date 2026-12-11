//! mc189rs 모드 SDK — ABI v1 (docs/lanes/mods.md §1) + v2 (docs/lanes/mods-v2-abi.md)
//! + v3 (docs/lanes/mods-v3-abi.md A3 확정 표·mods-v3-protocol.md B3 채널 표).
//!
//! `no_std` + `alloc`, 대상은 `wasm32-unknown-unknown`.
//! 모드는 [`Mod`] 트레이트를 구현하고 [`mc189_mod!`] 로 exports 와 `mc189-mod` 섹션을 만든다.
//!
//! v2 기능(`inv`·`ents`·`world`·`board`·`ctl`·`ui`·`hud::item` 등)을 쓰는 모드는 매크로에 `abi = 2` 를 줘야 한다
//! (`mc_abi()==2`). v1 모드가 v2 import 를 쓰면 호스트가 로드를 거부한다.
//! v3 기능(`pose`·`model`·`cam`·`content`·`modapi`)은 `abi = 3`. v3 도 **보이는 것만** 바꾼다 —
//! 히트박스·충돌·물리·서버로 가는 위치/시선에 닿는 API 는 없다.
//!
//! v4 (`abi = 4`, docs/lanes/mods-v4.md): v1~v3 전부 + v4 import 모듈. v4-core 는 [`fx`](파티클·커스텀 소리·빔·화면 효과,
//! import 모듈 `mc_fx`) — 역시 보이는/들리는 것만. v4 모드는 매크로에 `caps = [...]`(권한 요청, v4-caps 레인)를 적을 수 있다.
//!
//! 이득 기능(아무 패킷 보내기, 저절로 클릭·조준·이동, 블록 뚫고 그리기)은 ABI 에 아예 없다.
#![no_std]

extern crate alloc;

pub mod anim;
/// 키프레임 애니메이션 라이브러리 — 클라 `mc_anim` (모든 abi) · 서버 `mc_srv_anim` (docs/lanes/animlib.md)
pub mod animlib;
pub mod block;
pub mod board;
/// (v7) 몸 — 서버 `mc_srv_body` (abi 7, docs/lanes/mods-v7.md)
pub mod body;
pub mod cam;
/// (v4) 권한 기능 — 허가가 있어야 링크된다 (docs/lanes/mods-v4-caps.md)
pub mod caps;
pub mod chat;
pub mod config;
/// ---- sdkdx ---- SDK 판 ↔ ABI 판 표와 호환 약속
pub mod compat;
/// ---- sdkdx ---- 콘텐츠 한 번 선언 (블록·아이템·몹 → common 등록 + client 모양 + 훅 번호)
pub mod decl;
// ---- mods v6 컨테이너 ----
pub mod container;
pub mod store;
pub mod content;
pub mod fx;
pub mod ctl;
pub mod ents;
pub mod hud;
/// (v6 gameplay) 일반 입력 원시 기능 (import 모듈 `mc_input`, docs/lanes/brmod.md)
pub mod input;
pub mod inv;
// ---- mods v5 4단계 ---- 아이템 그림(클라)·아이템 동작(서버)
pub mod item;
pub mod srvitem;
pub mod json;
pub mod keys;
pub mod model;
pub mod modapi;
pub mod p4;
pub mod pose;
/// (v4) 렌더 — 후처리·모델 교체·동적 조명 (import 모듈 `mc_render`, docs/lanes/mods-v4-render.md)
pub mod render;
/// (v4) 3D 메시·고정 묶음·모델팩 (import 모듈 `mc_draw3`, `mc_abi >= 4` 면 링크 — v7 작업 때 들어옴, docs/lanes/mods-v7-render.md)
pub mod draw3;
/// (rtmpack, v7) 서버 모드 팩 읽기 (import 모듈 `mc_srv_pack`, docs/lanes/rtm-pack.md)
pub mod srvpack;
pub mod res;
/// (v5) 등록 — 블록·아이템 이름 (import 모듈 `mc_reg`, docs/lanes/mods-v5.md)
pub mod reg;
pub mod rt;
/// ---- sdkdx ---- 타입 있는 허브 설정 표 (`mc189_settings!(TABLE)`)
pub mod settings;
/// (v5) 서버 전용 (import 모듈 `mc_srv`, isrv 에서만)
pub mod srv;
pub mod srvblock;
/// (v5 5단계) 몹 — 서버 `mc_srv_ent` (isrv 에서만)
pub mod srvent;
// ---- mods v6 서버 ---- 서버 상태·이벤트 버스·모드 패킷 (docs/lanes/mods-v6-server.md)
pub mod srvdata;
pub mod srvevent;
/// ---- isplug ---- 서버 플러그인 (import 모듈 `mc_plugin`, docs/lanes/isplug.md) — [`mc189_plugin!`]
pub mod plugin;
pub mod net;
/// (v5 5단계) 몹 모양 — 클라 `mc_ent` (mc_client_init 안에서만)
pub mod ent;
/// (v7) 모드 소리 — 클라 `mc_sound` (abi 7)
pub mod sound;
pub mod sys;
mod types;
pub mod ui;
/// (v6) 자유 그리기 — SDF 도형·TTF 글꼴·흐림·자르기/변환 스택 (import 모듈 `mc_ui2`, docs/lanes/mods-v6-ui.md)
pub mod ui2;
pub mod v4;
/// ---- modev ---- 지금 접속 버전 (`mc.game_version`, abi >= 2)
pub mod ver;
/// ---- modev ---- ExtendVERSION 쓰기 도우미 — 버전마다 다른 정품 UI 배치·소리 이름을 맞춰 준다 (docs/lanes/extendversion.md)
pub mod ev;
pub mod world;
/// ---- sdkfriendly ---- 매크로 하나로 모드 만들기 ([`veil_mod!`])
pub mod veil;
/// ---- sdkfriendly ---- `use mc189_mod_sdk::prelude::*;` 한 줄로 자주 쓰는 것 전부 (`format!`·`String`·`Vec` 포함)
pub mod prelude;

pub use types::{ClientV1, EffectV2, EntityV2, ItemV2, PlayerV1};

/// ABI 버전 (v1 모드의 `mc_abi`).
pub const ABI_VERSION: u32 = 1;
/// v2 모드(`mc189_mod!(T, abi = 2, …)`)의 `mc_abi`.
pub const ABI_VERSION_V2: u32 = 2;
/// v3 모드(`mc189_mod!(T, abi = 3, …)`)의 `mc_abi`.
pub const ABI_VERSION_V3: u32 = 3;
/// v4 모드(`mc189_mod!(T, abi = 4, …)`)의 `mc_abi`.
pub const ABI_VERSION_V4: u32 = 4;
/// v5 (docs/lanes/mods-v5.md): 같은 wasm 이 클라·isrv 양쪽에서. [`mc189_mod_v5!`] 가 쓴다
pub const ABI_VERSION_V5: u32 = 5;
/// v7 (docs/lanes/mods-v7.md): v5 꼴 + `mc_srv_body`·`mc_sound`. `mc189_mod_v5!(abi = 7, …)`
pub const ABI_VERSION_V7: u32 = 7;
/// 이 SDK 의 판 (Cargo.toml version 과 같다). v4 모드는 `mc189-mod` 섹션의 `sdk` 칸에 적힌다.
pub const SDK_VERSION: &str = env!("CARGO_PKG_VERSION");
/// 매크로가 섹션에 적는 SDK 판 (매크로 안에서는 `env!` 가 모드 크레이트 판이 되므로 글자로 둔다 — 시험이 SDK_VERSION 과 같은지 본다)
#[doc(hidden)]
pub const __SDK_VERSION_LIT: &str = "0.5.2";

/// `subscribe` 마스크 비트.
pub mod sub {
    pub const TICK: u32 = 1 << 0;
    pub const HUD: u32 = 1 << 1;
    pub const CHAT_RECV: u32 = 1 << 2;
    pub const KEY: u32 = 1 << 3;
    pub const GUI_OPEN: u32 = 1 << 4;
    pub const JOIN: u32 = 1 << 5;
    pub const LEAVE: u32 = 1 << 6;
    pub const TITLE_SCREEN: u32 = 1 << 7;
    /// (v2) 서버→클라 패킷 읽기 전용 → [`crate::Event::PacketIn`]
    pub const PACKET_IN: u32 = 1 << 8;
    /// (v2) 월드 공간 그리기 → [`crate::Mod::world`] (`mc_world`)
    pub const WORLD: u32 = 1 << 9;
    /// (v2) 플러그인 채널 받기 → [`crate::Event::ChannelRecv`]
    pub const CHANNEL_RECV: u32 = 1 << 10;
    /// (v3) 모델 그리기 직전 뼈 자세 → [`crate::Event::Pose`]
    pub const POSE: u32 = 1 << 11;
    /// (v3) 서버 치장 이모트 상태 → [`crate::Event::Emote`]
    pub const EMOTE: u32 = 1 << 12;
    /// (v6 gameplay) 입력 자리 → [`crate::Mod::input`] (정품 마우스 처리 바로 앞, 틱마다). `mc_input` 을 쓰는 모드만 받는다
    pub const INPUT: u32 = 1 << 13;
}

/// 이벤트 종류 번호 (`mc_event` 의 kind).
pub mod kind {
    pub const CHAT_RECV: u32 = 2;
    pub const KEY: u32 = 3;
    pub const GUI_OPEN: u32 = 4;
    pub const JOIN: u32 = 5;
    pub const LEAVE: u32 = 6;
    pub const TITLE_SCREEN: u32 = 7;
    pub const PACKET_IN: u32 = 8;
    pub const WORLD: u32 = 9;
    pub const SCREEN_DRAW: u32 = 10;
    pub const SCREEN_MOUSE: u32 = 11;
    pub const SCREEN_KEY: u32 = 12;
    pub const CHANNEL_RECV: u32 = 13;
    pub const SCREEN_CLOSE: u32 = 14;
    pub const OPEN_SETTINGS: u32 = 15;
    pub const POSE: u32 = 16;
    /// (v3) 다른 모드가 내 함수를 부름 — B3 `abi::EV_MOD_CALL` (protocol §7). 구독 비트 없음.
    pub const MOD_CALL: u32 = 17;
    /// (v3) 모드끼리 API 의 답 — B3 `abi::EV_MOD_REPLY` (protocol §7). 구독 비트 없음.
    pub const MOD_REPLY: u32 = 18;
    /// (v3) 서버 치장 이모트 상태
    pub const EMOTE: u32 = 19;
    /// (v6 gameplay) 입력 자리 — 매크로가 [`crate::Mod::input`] 으로 넘긴다 (Event 로는 안 옴)
    pub const INPUT: u32 = 20;
}

/// 호스트가 `mc_event` 로 주는 이벤트.
#[derive(Debug, Clone, Copy)]
pub enum Event<'a> {
    /// 받은 채팅 (평문). 취소하면 채팅창에 안 들어간다.
    ChatRecv(&'a str),
    /// 키 (LWJGL 키 코드). 취소 불가.
    Key { code: i32, down: bool },
    GuiOpen(&'a str),
    Join(&'a str),
    Leave,
    TitleScreen,
    /// (v2) 서버→클라 패킷 (읽기 전용, 취소 불가). `body` 는 id 뒤 원본 본문.
    PacketIn { id: u8, body: &'a [u8] },
    /// (v2) 모드 화면 그리기. 여기서 `hud::*`·`ui::*` 를 부른다.
    ScreenDraw { gw: u32, gh: u32, mx: i32, my: i32, partial: f32 },
    /// (v2) 모드 화면 마우스.
    ScreenMouse { button: i32, down: bool, x: i32, y: i32 },
    /// (v2) 모드 화면 키. `ch` 는 글자(없으면 `None`).
    ScreenKey { code: i32, ch: Option<char> },
    /// (v2) 플러그인 채널 받기.
    ChannelRecv { channel: &'a str, data: &'a [u8] },
    /// (v2) 모드 화면이 닫힘 (Esc).
    ScreenClose,
    /// (v2) 「모드」 목록의 「설정」 버튼.
    OpenSettings,
    /// (v3) 모델 그리기 직전 (`pose_override`, PoseV3 32바이트). 여기서 [`pose::set`] 으로 뼈를 덮어쓴다 (그리기 전용, 취소 불가).
    Pose(pose::Pose),
    /// (v3) 다른 모드가 [`modapi::export`] 한 `name` 을 부름 (B3 protocol §7 `ModCall`, 구독 없음·불린 모드에만).
    /// 여기서 [`modapi::reply`] 로 답한다 (안 두면 빈 답, 코드는 늘 `OK`). 돌려주는 값은 호스트가 안 본다.
    /// 데이터: u16 caller 길이 (LE) + caller + u16 name 길이 (LE) + name + 나머지 data.
    ModCall { caller: &'a str, name: &'a str, data: &'a [u8] },
    /// (v3) [`modapi::call`] 의 답 (B3 protocol §7 `ModReply`, 구독 없음·부른 모드에만).
    /// 본문: u32 ticket (LE) · u8 code ([`modapi::OK`] 등) · 데이터. 부른 콜백 안에서는 오지 않는다.
    ModReply { ticket: u32, code: u8, data: &'a [u8] },
    /// (v3) 서버 치장 이모트 상태. 이름은 kind 3 치장 목록의 문자열이고, 자세표는 모드가 `Pose`에서 정한다.
    Emote { entity: i32, start_tick: u32, looping: bool, name: &'a str },
}

/// 모드 본체. 인스턴스는 `mc_init` 에서 [`Mod::init`] 로 한 번 만들어진다.
pub trait Mod: Sized + 'static {
    /// 로드 직후 1회. 키 등록·구독·설정 읽기를 여기서 한다.
    fn init() -> Self;
    /// 20Hz 클라 틱 (`sub::TICK` 구독 시).
    fn tick(&mut self) {}
    /// HUD 그리기 (`sub::HUD` 구독 시). `gw`,`gh` 는 GUI 배율 적용 후 화면 크기.
    fn hud(&mut self, _partial: f32, _gw: u32, _gh: u32) {}
    /// 이벤트. `true` 를 돌려주면 취소(취소 가능한 이벤트만 의미 있음).
    fn event(&mut self, _ev: Event<'_>) -> bool {
        false
    }
    /// (v2) 월드 공간 그리기 (`sub::WORLD` 구독 시, `mc_world`). `world::{line,bbox,text}` 는 여기서.
    fn world(&mut self, _partial: f32) {}
    /// 종료·모드 끄기 전.
    fn shutdown(&mut self) {}
    /// (v6 gameplay, `sub::INPUT` 구독 시) 입력 자리: 정품 runTick 의 마우스 처리 바로 앞, 틱마다 한 번.
    /// 여기서 [`input`] 의 키·단추·시선·핫바를 부르면 이 틱에 들어간다.
    fn input(&mut self) {}
}

#[doc(hidden)]
pub mod __private {
    use super::*;
    use core::cell::UnsafeCell;

    pub struct Slot<M>(UnsafeCell<Option<M>>);
    // wasm 은 단일 스레드.
    unsafe impl<M> Sync for Slot<M> {}
    impl<M> Slot<M> {
        pub const fn new() -> Self {
            Slot(UnsafeCell::new(None))
        }
        pub fn set(&self, m: M) {
            unsafe { *self.0.get() = Some(m) }
        }
        #[allow(clippy::mut_from_ref)]
        pub fn get(&self) -> Option<&mut M> {
            unsafe { (*self.0.get()).as_mut() }
        }
    }

    /// 이벤트 바이트를 [`Event`] 로. 모르는 종류·깨진 데이터는 `None`.
    pub fn parse_event<'a>(kind: u32, data: &'a [u8]) -> Option<Event<'a>> {
        Some(match kind {
            super::kind::CHAT_RECV => Event::ChatRecv(core::str::from_utf8(data).ok()?),
            super::kind::KEY => {
                if data.len() < 5 {
                    return None;
                }
                let code = i32::from_le_bytes([data[0], data[1], data[2], data[3]]);
                Event::Key { code, down: data[4] != 0 }
            }
            super::kind::GUI_OPEN => Event::GuiOpen(core::str::from_utf8(data).ok()?),
            super::kind::JOIN => Event::Join(core::str::from_utf8(data).ok()?),
            super::kind::LEAVE => Event::Leave,
            super::kind::TITLE_SCREEN => Event::TitleScreen,
            super::kind::PACKET_IN => Event::PacketIn { id: *data.first()?, body: &data[1..] },
            super::kind::SCREEN_DRAW => {
                if data.len() < 20 {
                    return None;
                }
                Event::ScreenDraw {
                    gw: u32::from_le_bytes(le4(data, 0)),
                    gh: u32::from_le_bytes(le4(data, 4)),
                    mx: i32::from_le_bytes(le4(data, 8)),
                    my: i32::from_le_bytes(le4(data, 12)),
                    partial: f32::from_le_bytes(le4(data, 16)),
                }
            }
            super::kind::SCREEN_MOUSE => {
                if data.len() < 13 {
                    return None;
                }
                Event::ScreenMouse {
                    button: i32::from_le_bytes(le4(data, 0)),
                    down: data[4] != 0,
                    x: i32::from_le_bytes(le4(data, 5)),
                    y: i32::from_le_bytes(le4(data, 9)),
                }
            }
            super::kind::SCREEN_KEY => {
                if data.len() < 8 {
                    return None;
                }
                let c = u32::from_le_bytes(le4(data, 4));
                Event::ScreenKey { code: i32::from_le_bytes(le4(data, 0)), ch: if c == 0 { None } else { char::from_u32(c) } }
            }
            super::kind::CHANNEL_RECV => {
                if data.len() < 2 {
                    return None;
                }
                let n = u16::from_le_bytes([data[0], data[1]]) as usize;
                let name = data.get(2..2 + n)?;
                Event::ChannelRecv { channel: core::str::from_utf8(name).ok()?, data: &data[2 + n..] }
            }
            super::kind::SCREEN_CLOSE => Event::ScreenClose,
            super::kind::OPEN_SETTINGS => Event::OpenSettings,
            super::kind::POSE => {
                pose::stash(data);
                Event::Pose(pose::Pose::from_bytes(data)?)
            }
            // 내놓은 함수가 없는 모드(부르기만 하는 쪽)는 호스트가 canonical 17 ModReply 를 보낸다
            super::kind::MOD_CALL if !crate::modapi::exported() => {
                if data.len() < 5 {
                    return None;
                }
                Event::ModReply { ticket: u32::from_le_bytes(le4(data, 0)), code: data[4], data: &data[5..] }
            }
            super::kind::MOD_CALL => {
                let (caller, rest) = str16(data)?;
                let (name, rest) = str16(rest)?;
                Event::ModCall { caller, name, data: rest }
            }
            super::kind::MOD_REPLY => {
                if data.len() < 5 {
                    return None;
                }
                Event::ModReply { ticket: u32::from_le_bytes(le4(data, 0)), code: data[4], data: &data[5..] }
            }
            super::kind::EMOTE => {
                if data.len() < 10 {
                    return None;
                }
                let n = data[9] as usize;
                let name = data.get(10..10 + n)?;
                Event::Emote {
                    entity: i32::from_le_bytes(le4(data, 0)),
                    start_tick: u32::from_le_bytes(le4(data, 4)),
                    looping: data[8] != 0,
                    name: core::str::from_utf8(name).ok()?,
                }
            }
            _ => return None,
        })
    }

    fn str16(d: &[u8]) -> Option<(&str, &[u8])> {
        let n = u16::from_le_bytes([*d.first()?, *d.get(1)?]) as usize;
        Some((core::str::from_utf8(d.get(2..2 + n)?).ok()?, &d[2 + n..]))
    }

    fn le4(d: &[u8], o: usize) -> [u8; 4] {
        [d[o], d[o + 1], d[o + 2], d[o + 3]]
    }

    /// ---- sdkfriendly ---- `s` 안에 `pat` 이 몇 번 (const)
    pub const fn count(s: &str, pat: &str) -> usize {
        let (s, p) = (s.as_bytes(), pat.as_bytes());
        let mut n = 0;
        let mut i = 0;
        while i + p.len() <= s.len() {
            let mut k = 0;
            while k < p.len() && s[i + k] == p[k] {
                k += 1;
            }
            if k == p.len() {
                n += 1;
            }
            i += 1;
        }
        n
    }

    /// ---- sdkfriendly ---- [`veil_mod!`](crate::veil_mod) 매니페스트 검사 (컴파일 때)
    pub const fn veil_check_json(j: &str) {
        if count(j, "\"id\":\"") != 1 {
            panic!("veil_mod!: `id: \"my_mod\"` 칸이 없거나 두 번 있다 (꼭 한 번)");
        }
        if count(j, "\"name\":\"") != 1 {
            panic!("veil_mod!: `name: \"…\"` 칸이 없거나 두 번 있다 (꼭 한 번)");
        }
        if count(j, "\"version\":\"") != 1 {
            panic!("veil_mod!: `version: \"0.1.0\"` 칸이 없거나 두 번 있다 (꼭 한 번)");
        }
        let keys = ["\"side\":", "\"category\":", "\"groups\":", "\"caps\":", "\"depends\":"];
        let mut i = 0;
        while i < keys.len() {
            if count(j, keys[i]) > 1 {
                panic!("veil_mod!: side·category·groups·caps·depends 중 하나를 두 번 썼다");
            }
            i += 1;
        }
    }

    /// ---- sdkfriendly ---- [`veil_mod!`](crate::veil_mod) 판 검사 (컴파일 때)
    pub const fn veil_check_abi(abi: u32, v5: bool) {
        if !crate::compat::known(abi) {
            panic!("veil_mod!: abi 는 1·2·3·4·5·7 중 하나 (6 은 없다 — v6 기능은 groups 로 쓴다). 모르겠으면 abi 칸을 지우면 매크로가 고른다");
        }
        if v5 && abi < 5 {
            panic!("veil_mod!: 블록·아이템·서버 칸(content·common·client·server_*·event·*_hook …)을 쓰는 모드는 abi 5 나 7 이다 — abi 칸을 지우면 알아서 5");
        }
    }

    pub const fn json_bytes<const N: usize>(s: &str) -> [u8; N] {
        let b = s.as_bytes();
        let mut a = [0u8; N];
        let mut i = 0;
        while i < N {
            a[i] = b[i];
            i += 1;
        }
        a
    }
}

/// 모드 exports(`mc_abi`·`mc_alloc`·`mc_init`·`mc_tick`·`mc_hud`·`mc_event`·`mc_shutdown`)와
/// `mc189-mod` 커스텀 섹션을 만든다.
///
/// ```ignore
/// mc189_mod!(MyMod, id = "my_mod", name = "My Mod", version = "1.0.0",
///            description = "설명", authors = ["me"]);
/// ```
/// v2 모드는 타입 뒤에 `abi = 2,` 를 넣는다 (`mc_abi()==2`, `mc_world` export 추가):
/// ```ignore
/// mc189_mod!(MyMod, abi = 2, id = "my_mod", …);
/// ```
/// v3 모드는 `abi = 3,` (`mc_abi()==3`, `mc_world` 도 있다). abi 를 안 주면 v1.
/// v4 모드는 `abi = 4,` — 섹션에 `sdk` 판이 적히고, 끝에 `caps = ["move", …]` 로 권한 기능을 요청할 수 있다 (없으면 빈 목록):
/// ```ignore
/// mc189_mod!(MyMod, abi = 4, id = "my_mod", name = "…", version = "1.0.0", description = "…", authors = ["me"]);
/// mc189_mod!(MyMod, abi = 4, id = "my_mod", name = "…", version = "1.0.0", description = "…", authors = ["me"], caps = ["move"]);
/// ```
/// 문자열 리터럴에는 `"` 와 `\` 를 넣지 마라 (JSON 으로 그대로 들어간다).
/// (v5) 같은 wasm 이 클라·서버(isrv) 양쪽에서 도는 모드 (docs/lanes/mods-v5.md). `mc_abi() == 5`.
///
/// ```ignore
/// fn common() { reg::block("ore"); reg::item("gem"); }
/// mc189_mod_v5!(id = "my_mod", name = "내 모드", version = "1.0.0", description = "…", authors = ["나"], common = common);
/// ```
/// 선택: `side = "both" | "client" | "server"`, `server_tick = 함수` (isrv 가 틱마다, 예산 2 ms),
/// (3단계) `block_hook = 함수`(isrv 블록 훅, [`srvblock`]), `client_te = 함수`(클라 타일 바이트).
/// (4단계) `item_hook = 함수`(isrv 아이템 훅, [`srvitem`]).
/// (5단계) `ent_hook = 함수`(isrv 몹 훅, [`srvent`]) — `item_hook` 뒤에 쓴다.
/// (v6 서버) `server_init = 함수`(isrv 만 한 번 — 구독·명령 등록), `event = 함수`(isrv 이벤트 버스, [`srvevent`]), `net_recv = 함수`(클라가 [`net`] 바이트를 받을 때) — 맨 뒤에 쓴다.
/// (mods v6) `groups = ["base", "render", …]` — 매니페스트 `groups`. 선언 밖 그룹의 import 는 링크가 거부한다
/// (docs/lanes/mods-v6.md §1.2). 안 적으면 v1~v5 방식(1~5단계 그룹 암묵)이고 v6 새 그룹(ui·gameplay·net …)은 쓸 수 없다.
/// v1~v4 의 [`Mod`] 트레이트(HUD·키 등)는 1단계 v5 매크로에 아직 없다 — 등록만.
#[macro_export]
macro_rules! mc189_mod_v5 {
    ($(abi = $abi:literal,)? id = $id:literal, name = $name:literal, version = $ver:literal, description = $desc:literal,
     authors = [$first:literal $(, $rest:literal)* $(,)?] $(, groups = [$g0:literal $(, $g:literal)* $(,)?])? $(, depends = [$d0:literal $(, $d:literal)* $(,)?])? $(, side = $side:literal)?, common = $common:path
     $(, client = $client:path)? $(, server_tick = $tick:path)?
     $(, block_hook = $bhook:path)? $(, client_te = $cte:path)? $(, item_hook = $ihook:path)? $(, ent_hook = $ehook:path)?
     $(, server_init = $sinit:path)? $(, event = $evf:path)? $(, net_recv = $nrf:path)? $(, container_hook = $chook:path)? $(, container_draw = $cdraw:path)? $(,)?) => {
        const _: () = {
            const JSON: &str = concat!(
                "{\"id\":\"", $id, "\",\"name\":\"", $name, "\",\"version\":\"", $ver,
                "\",\"description\":\"", $desc, "\",\"authors\":[\"", $first, "\""
                $(, ",\"", $rest, "\"")*, "],\"sdk\":\"0.5.2\""
                $(, ",\"groups\":[\"", $g0, "\"" $(, ",\"", $g, "\"")*, "]")?
                $(, ",\"depends\":[\"", $d0, "\"" $(, ",\"", $d, "\"")*, "]")?
                $(, ",\"side\":\"", $side, "\"")?, "}"
            );
            #[link_section = "mc189-mod"]
            static INFO: [u8; JSON.len()] = $crate::__private::json_bytes::<{ JSON.len() }>(JSON);

            #[no_mangle]
            pub extern "C" fn mc_abi() -> u32 {
                // (v7) `abi = 7` 이면 7 — 아니면 5 그대로
                #[allow(unused_mut, unused_assignments)]
                let mut a = $crate::ABI_VERSION_V5;
                $( a = $abi; )?
                a
            }
            #[no_mangle]
            pub extern "C" fn mc_alloc(len: u32) -> u32 {
                $crate::rt::event_buf(len)
            }
            #[no_mangle]
            pub extern "C" fn mc_common_init() {
                $common();
            }
            $(
            #[no_mangle]
            pub extern "C" fn mc_client_init() {
                $client();
            }
            )?
            $(
            #[no_mangle]
            pub extern "C" fn mc_server_tick() {
                $tick();
            }
            )?
            $(
            /// (3단계) isrv 가 블록 훅마다 — 함수는 `fn(&srvblock::Hook) -> i32`
            #[no_mangle]
            pub extern "C" fn mc_block_hook(ev: i32, blk: i32, x: i32, y: i32, z: i32, meta: i32, a: i32, b: i32) -> i32 {
                $bhook(&$crate::srvblock::Hook { ev, blk: blk as u32, x, y, z, meta: meta as u8, a, b })
            }
            )?
            $(
            /// (3단계) 클라가 `gesshoku:te` 를 받을 때 — 함수는 `fn(blk: u32, x, y, z, data: &[u8])`
            #[no_mangle]
            pub extern "C" fn mc_client_te(blk: i32, x: i32, y: i32, z: i32, p: i32, n: i32) {
                let data: &[u8] = if n <= 0 { &[] } else { unsafe { core::slice::from_raw_parts(p as usize as *const u8, n as usize) } };
                $cte(blk as u32, x, y, z, data);
            }
            )?
            $(
            /// ---- mods v5 4단계 ---- isrv 가 아이템 훅마다 — 함수는 `fn(&srvitem::Hook) -> i32`
            #[no_mangle]
            pub extern "C" fn mc_item_hook(ev: i32, item: i32, eid: i32, x: i32, y: i32, z: i32, c: i32, damage: i32) -> i32 {
                $ihook(&$crate::srvitem::Hook { ev, item: item as u32, eid, x, y, z, c, damage })
            }
            )?
            $(
            /// (5단계 ---- mods v5 5단계 ----) isrv 가 몹 훅마다 — 함수는 `fn(&srvent::Hook) -> i32`
            #[no_mangle]
            pub extern "C" fn mc_ent_hook(ev: i32, ent: i32, eid: i32, src: i32, by: i32, amount: f32) -> i32 {
                $ehook(&$crate::srvent::Hook { ev, ent: ent as u32, eid, src, by, amount })
            }
            )?
            $(
            /// ---- mods v6 서버 ---- isrv 가 mc_common_init 바로 뒤 한 번 (구독·명령·마법 부여 등록 자리 — 클라에서는 안 불림)
            #[no_mangle]
            pub extern "C" fn mc_server_init() {
                $sinit();
            }
            )?
            $(
            /// ---- mods v6 서버 ---- isrv 이벤트 버스 — 함수는 `fn(&srvevent::Event) -> bool` (true = 막기). 1 = 막기
            #[no_mangle]
            pub extern "C" fn mc_server_event(_kind: i32, _phase: i32) -> i32 {
                match $crate::srvevent::current() {
                    Some(e) => $evf(&e) as i32,
                    None => 0,
                }
            }
            )?
            $(
            /// ---- mods v6 서버 ---- 클라가 같은 모드 서버 쪽 바이트를 받을 때 — 함수는 `fn(&[u8])`
            #[no_mangle]
            pub extern "C" fn mc_net_recv(p: i32, n: i32) {
                let data: &[u8] = if n <= 0 { &[] } else { unsafe { core::slice::from_raw_parts(p as usize as *const u8, n as usize) } };
                $nrf(data);
            }
            )?
            $(
            /// ---- mods v6 컨테이너 ---- isrv 가 컨테이너 사건마다 — 함수는 `fn(&container::Hook) -> i32`
            #[no_mangle]
            pub extern "C" fn mc_container_hook(ev: i32, blk: i32, x: i32, y: i32, z: i32, a: i32, b: i32) -> i32 {
                $chook(&$crate::container::Hook { ev, blk: blk as u32, x, y, z, a, b })
            }
            )?
            $(
            /// ---- mods v6 컨테이너 ---- 클라가 내 컨테이너 창을 그릴 때마다 (배경·칸 다음, 아이템 앞) — hud 그리기 함수를 쓸 수 있다.
            /// 함수는 `fn(&container::Draw)`
            #[no_mangle]
            pub extern "C" fn mc_container_draw(blk: i32, x: i32, y: i32, z: i32, left: i32, top: i32, mx: i32, my: i32) {
                $cdraw(&$crate::container::Draw { blk: blk as u32, x, y, z, left, top, mx, my });
            }
            )?
        };
    };
}

/// ---- isplug ---- Umbra **서버 플러그인** (docs/lanes/isplug.md). `plugins/<이름>.wasm` 으로 서버에만 둔다 (클라에 안 감).
///
/// ```ignore
/// fn enable() { plugin::command(&plugin::Command { name: "spawn", ..Default::default() }); }
/// fn event(e: &srvevent::Event) -> bool { false }
/// mc189_plugin!(id = "welcome", name = "Welcome", version = "1.0.0", description = "환영", authors = ["나"],
///     depend = ["core"], softdepend = ["chat"], loadbefore = ["late"],
///     permissions = [("welcome.spawn", "true", "/spawn 쓰기"), ("welcome.admin", "op", "관리")],
///     enable = enable, disable = disable, tick = tick, event = event);
/// ```
/// - `enable`: 켤 때 한 번 (`mc_server_init`) — 명령·구독·작업 등록. 아직 서버를 안 본다 (플레이어에게 말하려면 `run_later(0, …)`).
/// - `disable`: 끌 때·다시 불러오기 직전 한 번 (`mc_plugin_disable`) — 저장 등. 작업·구독·명령은 Umbra 가 지운다.
/// - `tick`: 틱마다 (`mc_server_tick`, 예산은 모드와 같다).
/// - `event`: [`srvevent`] 사건 + 내 명령(CMD_RUN·CMD_COMPLETE) + 작업([`plugin::kind::TASK`]) + 서비스 바뀜([`plugin::kind::SERVICE`]). true = 막기.
/// - ---- isplug2 ---- `service`: 다른 플러그인이 내 서비스를 부를 때 (`mc_plugin_service`) — `fn(&plugin::ServiceRequest) -> Result<String, String>`
///   (Err = 거절, 글은 부른 쪽에 [`plugin::ServiceError::Refused`] 로 간다).
/// `depend`·`softdepend`·`loadbefore`·`permissions`(노드, 기본값 true·false·op·not_op, 설명)·
/// `provides`(내놓는 서비스)·`uses`(꼭 쓰는 서비스)·`softuses`(있으면 쓰는 서비스)는 선택. 문자열에 `"`·`\` 금지.
#[macro_export]
macro_rules! mc189_plugin {
    (id = $id:literal, name = $name:literal, version = $ver:literal, description = $desc:literal,
     authors = [$first:literal $(, $rest:literal)* $(,)?]
     $(, depend = [$($dep:literal),* $(,)?])?
     $(, softdepend = [$($sdep:literal),* $(,)?])?
     $(, loadbefore = [$($lb:literal),* $(,)?])?
     $(, permissions = [$(($pn:literal, $pd:literal, $pdesc:literal)),* $(,)?])?
     $(, provides = [$($prov:literal),* $(,)?])?
     $(, uses = [$($use:literal),* $(,)?])?
     $(, softuses = [$($suse:literal),* $(,)?])?
     , enable = $enable:path $(, disable = $disable:path)? $(, tick = $tick:path)? $(, event = $evf:path)? $(, service = $svcf:path)? $(,)?) => {
        const _: () = {
            const JSON: &str = concat!(
                "{\"id\":\"", $id, "\",\"name\":\"", $name, "\",\"version\":\"", $ver,
                "\",\"description\":\"", $desc, "\",\"authors\":[\"", $first, "\""
                $(, ",\"", $rest, "\"")*, "],\"sdk\":\"0.5.2\",\"side\":\"server\",\"plugin\":{\"depend\":["
                $($(, "\"", $dep, "\",")*)?, "\"\"],\"softdepend\":["
                $($(, "\"", $sdep, "\",")*)?, "\"\"],\"loadbefore\":["
                $($(, "\"", $lb, "\",")*)?, "\"\"],\"permissions\":{"
                $($(, "\"", $pn, "\":{\"default\":\"", $pd, "\",\"description\":\"", $pdesc, "\"},")*)?, "\"\":null},\"provides\":["
                $($(, "\"", $prov, "\",")*)?, "\"\"],\"uses\":["
                $($(, "\"", $use, "\",")*)?, "\"\"],\"softuses\":["
                $($(, "\"", $suse, "\",")*)?, "\"\"]}}"
            );
            #[link_section = "mc189-mod"]
            static INFO: [u8; JSON.len()] = $crate::__private::json_bytes::<{ JSON.len() }>(JSON);

            #[no_mangle]
            pub extern "C" fn mc_abi() -> u32 {
                $crate::ABI_VERSION_V5
            }
            #[no_mangle]
            pub extern "C" fn mc_alloc(len: u32) -> u32 {
                $crate::rt::event_buf(len)
            }
            /// 플러그인은 등록이 없다 (빈 공통 초기화 — Veil v5 표시)
            #[no_mangle]
            pub extern "C" fn mc_common_init() {}
            #[no_mangle]
            pub extern "C" fn mc_server_init() {
                $enable();
            }
            $(
            #[no_mangle]
            pub extern "C" fn mc_plugin_disable() {
                $disable();
            }
            )?
            $(
            #[no_mangle]
            pub extern "C" fn mc_server_tick() {
                $tick();
            }
            )?
            #[no_mangle]
            pub extern "C" fn mc_server_event(_kind: i32, _phase: i32) -> i32 {
                #[allow(unused_variables)]
                let e = match $crate::srvevent::current() {
                    Some(e) => e,
                    None => return 0,
                };
                #[allow(unused_mut, unused_assignments)]
                let mut r = false;
                $( r = $evf(&e); )?
                r as i32
            }
            $(
            #[no_mangle]
            pub extern "C" fn mc_plugin_service(slot: i32) -> i32 {
                $crate::plugin::__service_return($svcf(&$crate::plugin::ServiceRequest { slot }))
            }
            )?
        };
    };
}

/// (HUD 배치 편집) [`hud::part`] 조각의 id·이름표 — 커스텀 섹션 `mc189-hud` 에 적는다 (순서 = 조각 번호).
/// id 는 `[a-z0-9_]{1,32}`. `mc189-mod` 와 따로 둔 섹션이라 옛 게임은 읽지 않는다 (모드는 그대로 돈다).
///
/// ```ignore
/// mc189_hud_parts!("fps" = "FPS", "cps" = "CPS");
/// ```
#[macro_export]
macro_rules! mc189_hud_parts {
    ($id0:literal = $n0:literal $(, $id:literal = $n:literal)* $(,)?) => {
        const _: () = {
            const JSON: &str = concat!(
                "{\"parts\":[{\"id\":\"", $id0, "\",\"name\":\"", $n0, "\"}"
                $(, ",{\"id\":\"", $id, "\",\"name\":\"", $n, "\"}")*, "]}"
            );
            #[link_section = "mc189-hud"]
            static HUD_PARTS: [u8; JSON.len()] = $crate::__private::json_bytes::<{ JSON.len() }>(JSON);
        };
    };
}

/// (허브 설정 화면) 게임 안 月蝕 허브 「모드」 칸·설정 화면에 보일 설정 표 — 커스텀 섹션 `mc189-settings` 에 JSON 그대로 적는다.
/// `mc189-mod` 와 따로 둔 섹션이라 옛 게임은 읽지 않는다 (모드는 그대로 돈다). 값은 [`config`](crate::config) 의 문자열 값이다 —
/// 허브가 바꾼 값을 바로 보려면 `hud`·`tick` 에서 `config::get` 으로 읽는다 (init 에서 한 번만 읽으면 다음 실행부터 보인다).
///
/// ```ignore
/// mc189_settings!(r##"{"category":"hud","icon":"gauge","tabs":["일반","모양"],"items":[
///   {"key":"show_cps","name":"CPS 표시","type":"check","default":"1"},
///   {"key":"size","name":"크기","type":"choice","options":[["1","작게"],["2","보통"],["3","크게"]],"default":"2","tab":1},
///   {"key":"alpha","name":"배경 투명도","type":"slider","min":0,"max":100,"step":5,"unit":"%","default":"60","tab":1},
///   {"key":"color","name":"글자 색","type":"color","default":"#ffffff","tab":1}
/// ]}"##);
/// ```
/// - `category`: `hud` · `combat` · `screen` · `util` (허브 탭). `icon`: gauge · keyboard · shirt · flask · pin · run · zoom · clock ·
///   crosshair · waves · chat · film · map · compass · signal · bolt · eye · cube
/// - `type`: `check`("1"/"0") · `choice`(한 덩어리 칸) · `slider`(min·max·step·unit) · `dropdown`(options) · `color`("#rrggbb") · `key`(LWJGL 번호)
/// - JSON 에 `"#` 가 들어가면(색 기본값) `r##"…"##` 로 감싼다
/// - 항목마다 `tab`(tabs 번호) · `tip`(마우스를 올렸을 때 짧은 도움말) 은 없어도 된다
///
/// (sdkdx) JSON 대신 [`settings::Table`] 상수를 주면 키·탭·기본값을 컴파일 때 검사하고, 읽기도 같은 상수로 한다:
/// ```ignore
/// const SHOW: settings::Check = settings::Check::new("show_cps", "CPS 표시", true);
/// const T: settings::Table = settings::Table::new(settings::Category::Hud, settings::Icon::Gauge).items(&[SHOW.item()]);
/// mc189_settings!(T);
/// if SHOW.get() { /* … */ }
/// ```
#[macro_export]
macro_rules! mc189_settings {
    ($json:literal) => {
        const _: () = {
            const JSON: &str = $json;
            #[link_section = "mc189-settings"]
            static SETTINGS: [u8; JSON.len()] = $crate::__private::json_bytes::<{ JSON.len() }>(JSON);
        };
    };
    // ---- sdkdx ---- 타입 있는 표 ([`settings::Table`]): 컴파일 때 검사하고 같은 JSON 을 적는다
    ($table:path) => {
        // 안쪽 이름은 모드의 상수 이름(SETTINGS·T …)과 겹치지 않게 (겹치면 $table 이 안쪽을 가리켜 순환이 된다)
        const __MC189_SETTINGS_TABLE: $crate::settings::Table = $table;
        const _: () = {
            const _: () = __MC189_SETTINGS_TABLE.check();
            const __MC189_SETTINGS_LEN: usize = __MC189_SETTINGS_TABLE.json_len();
            #[link_section = "mc189-settings"]
            static __MC189_SETTINGS_JSON: [u8; __MC189_SETTINGS_LEN] = __MC189_SETTINGS_TABLE.json::<__MC189_SETTINGS_LEN>();
        };
    };
}

#[macro_export]
macro_rules! mc189_mod {
    // ---- modev ---- 모드 사이 의존 `depends = ["extendversion@>=1.0", …]` (docs/lanes/extendversion.md §1). abi = 4, groups 뒤 맨 끝:
    //   mc189_mod!(M, abi = 4, id = "x", name = "…", version = "1.0.0", description = "…", authors = ["me"], groups = ["base"], depends = ["extendversion@>=1.0"]);
    // 게임이 의존 모드를 먼저 켜고, 없거나 판이 안 맞으면 이 모드를 켜지 않고 까닭을 모드 화면에 보인다.
    ($ty:ty, abi = 4, id = $id:literal, name = $name:literal, version = $ver:literal,
     description = $desc:literal, authors = [$($a:literal),+ $(,)?],
     groups = [$g0:literal $(, $g:literal)* $(,)?], depends = [$d0:literal $(, $d:literal)* $(,)?] $(,)?) => {
        $crate::mc189_mod!(@body $ty, $crate::ABI_VERSION_V4,
            [",\"sdk\":\"0.5.2\",\"caps\":[],\"groups\":[\"", $g0, "\"" $(, ",\"", $g, "\"")*, "],\"depends\":[\"", $d0, "\"" $(, ",\"", $d, "\"")*, "]"],
            id = $id, name = $name, version = $ver, description = $desc, authors = [$($a),+]);
        $crate::mc189_mod!(@world $ty);
    };
    // ---- modaisdk ---- (mods v6) abi = 4 모드도 매니페스트 `groups` 를 적는다 — `mc_ui2`(ui) 같은 v6 그룹은 적어야 링크된다
    // (docs/lanes/mods-v6.md §1.2). `groups` 는 맨 끝 (caps 가 있으면 그 뒤):
    //   mc189_mod!(M, abi = 4, id = "x", name = "…", version = "1.0.0", description = "…", authors = ["me"], groups = ["base", "ui"]);
    ($ty:ty, abi = 4, id = $id:literal, name = $name:literal, version = $ver:literal,
     description = $desc:literal, authors = [$($a:literal),+ $(,)?], caps = [$c0:literal $(, $c:literal)* $(,)?],
     groups = [$g0:literal $(, $g:literal)* $(,)?] $(,)?) => {
        $crate::mc189_mod!(@body $ty, $crate::ABI_VERSION_V4,
            [",\"sdk\":\"0.5.2\",\"caps\":[\"", $c0, "\"" $(, ",\"", $c, "\"")*, "],\"groups\":[\"", $g0, "\"" $(, ",\"", $g, "\"")*, "]"],
            id = $id, name = $name, version = $ver, description = $desc, authors = [$($a),+]);
        $crate::mc189_mod!(@world $ty);
    };
    ($ty:ty, abi = 4, id = $id:literal, name = $name:literal, version = $ver:literal,
     description = $desc:literal, authors = [$($a:literal),+ $(,)?] $(, caps = [])?,
     groups = [$g0:literal $(, $g:literal)* $(,)?] $(,)?) => {
        $crate::mc189_mod!(@body $ty, $crate::ABI_VERSION_V4,
            [",\"sdk\":\"0.5.2\",\"caps\":[],\"groups\":[\"", $g0, "\"" $(, ",\"", $g, "\"")*, "]"],
            id = $id, name = $name, version = $ver, description = $desc, authors = [$($a),+]);
        $crate::mc189_mod!(@world $ty);
    };
    ($ty:ty, abi = 4, id = $id:literal, name = $name:literal, version = $ver:literal,
     description = $desc:literal, authors = [$($a:literal),+ $(,)?], caps = [] $(,)?) => {
        $crate::mc189_mod!($ty, abi = 4, id = $id, name = $name, version = $ver, description = $desc, authors = [$($a),+]);
    };
    ($ty:ty, abi = 4, id = $id:literal, name = $name:literal, version = $ver:literal,
     description = $desc:literal, authors = [$($a:literal),+ $(,)?], caps = [$c0:literal $(, $c:literal)* $(,)?] $(,)?) => {
        $crate::mc189_mod!(@body $ty, $crate::ABI_VERSION_V4, [",\"sdk\":\"0.5.2\",\"caps\":[\"", $c0, "\"" $(, ",\"", $c, "\"")*, "]"],
            id = $id, name = $name, version = $ver, description = $desc, authors = [$($a),+]);
        $crate::mc189_mod!(@world $ty);
    };
    // (mods v6) v4 모드도 매니페스트 `groups` 를 적을 수 있다 — 예: `groups = ["base", "gameplay"]` (docs/lanes/mods-v6.md §1.2)
    ($ty:ty, abi = 4, id = $id:literal, name = $name:literal, version = $ver:literal,
     description = $desc:literal, authors = [$($a:literal),+ $(,)?], groups = [$g0:literal $(, $g:literal)* $(,)?] $(,)?) => {
        $crate::mc189_mod!(@body $ty, $crate::ABI_VERSION_V4, [",\"sdk\":\"0.5.2\",\"caps\":[],\"groups\":[\"", $g0, "\"" $(, ",\"", $g, "\"")*, "]"],
            id = $id, name = $name, version = $ver, description = $desc, authors = [$($a),+]);
        $crate::mc189_mod!(@world $ty);
    };
    ($ty:ty, abi = 4, id = $id:literal, name = $name:literal, version = $ver:literal,
     description = $desc:literal, authors = [$($a:literal),+ $(,)?] $(,)?) => {
        $crate::mc189_mod!(@body $ty, $crate::ABI_VERSION_V4, [",\"sdk\":\"0.5.2\",\"caps\":[]"],
            id = $id, name = $name, version = $ver, description = $desc, authors = [$($a),+]);
        $crate::mc189_mod!(@world $ty);
    };
    ($ty:ty, abi = 3, $($rest:tt)*) => {
        $crate::mc189_mod!(@body $ty, $crate::ABI_VERSION_V3, $($rest)*);
        $crate::mc189_mod!(@world $ty);
    };
    ($ty:ty, abi = 2, $($rest:tt)*) => {
        $crate::mc189_mod!(@body $ty, $crate::ABI_VERSION_V2, $($rest)*);
        $crate::mc189_mod!(@world $ty);
    };
    (@world $ty:ty) => {
        const _: () = {
            #[no_mangle]
            pub extern "C" fn mc_world(partial: f32) {
                if let Some(m) = __MC189_SLOT.get() {
                    <$ty as $crate::Mod>::world(m, partial);
                }
            }
        };
    };
    ($ty:ty, abi = 1, $($rest:tt)*) => {
        $crate::mc189_mod!(@body $ty, $crate::ABI_VERSION, $($rest)*);
    };
    ($ty:ty, id = $($rest:tt)*) => {
        $crate::mc189_mod!(@body $ty, $crate::ABI_VERSION, id = $($rest)*);
    };
    (@body $ty:ty, $abi:expr, id = $id:literal, $($rest:tt)*) => {
        $crate::mc189_mod!(@body $ty, $abi, [], id = $id, $($rest)*);
    };
    (@body $ty:ty, $abi:expr, [$($extra:literal),*], id = $id:literal, name = $name:literal, version = $ver:literal,
     description = $desc:literal, authors = [$first:literal $(, $rest:literal)*]) => {
        static __MC189_SLOT: $crate::__private::Slot<$ty> = $crate::__private::Slot::new();
        const _: () = {
            const JSON: &str = concat!(
                "{\"id\":\"", $id, "\",\"name\":\"", $name, "\",\"version\":\"", $ver,
                "\",\"description\":\"", $desc, "\",\"authors\":[\"", $first, "\""
                $(, ",\"", $rest, "\"")*, "]"
                $(, $extra)*, "}"
            );
            // #[used] 를 붙이면 wasm 데이터 구역에도 한 벌 더 들어간다 — link_section 만으로 커스텀 섹션은 남는다
            #[link_section = "mc189-mod"]
            static INFO: [u8; JSON.len()] = $crate::__private::json_bytes::<{ JSON.len() }>(JSON);

            #[no_mangle]
            pub extern "C" fn mc_abi() -> u32 {
                $abi
            }
            #[no_mangle]
            pub extern "C" fn mc_alloc(len: u32) -> u32 {
                $crate::rt::event_buf(len)
            }
            #[no_mangle]
            pub extern "C" fn mc_init() {
                __MC189_SLOT.set(<$ty as $crate::Mod>::init());
            }
            #[no_mangle]
            pub extern "C" fn mc_tick() {
                if let Some(m) = __MC189_SLOT.get() {
                    <$ty as $crate::Mod>::tick(m);
                }
            }
            #[no_mangle]
            pub extern "C" fn mc_hud(partial: f32, gw: u32, gh: u32) {
                if let Some(m) = __MC189_SLOT.get() {
                    <$ty as $crate::Mod>::hud(m, partial, gw, gh);
                }
            }
            #[no_mangle]
            pub extern "C" fn mc_event(kind: u32, ptr: u32, len: u32) -> u32 {
                if kind == $crate::kind::INPUT {
                    if let Some(m) = __MC189_SLOT.get() {
                        <$ty as $crate::Mod>::input(m);
                    }
                    $crate::rt::event_done();
                    return 0;
                }
                let data: &[u8] = if len == 0 {
                    &[]
                } else {
                    unsafe { core::slice::from_raw_parts(ptr as *const u8, len as usize) }
                };
                let r = match (__MC189_SLOT.get(), $crate::__private::parse_event(kind, data)) {
                    (Some(m), Some(ev)) => <$ty as $crate::Mod>::event(m, ev) as u32,
                    _ => 0,
                };
                $crate::rt::event_done();
                r
            }
            #[no_mangle]
            pub extern "C" fn mc_shutdown() {
                if let Some(m) = __MC189_SLOT.get() {
                    <$ty as $crate::Mod>::shutdown(m);
                }
            }
        };
    };
}

/// 로그 (stderr `[mod:<id>] …`).
pub fn log(msg: &str) {
    unsafe { sys::log(msg.as_ptr() as u32, msg.len() as u32) }
}

/// 이벤트 구독 (`sub::*` 비트 OR).
pub fn subscribe(mask: u32) {
    unsafe { sys::subscribe(mask) }
}

/// 밀리초 시계 (호스트 정의 — 유닉스 에포크 ms 로 가정).
pub fn now_ms() -> u64 {
    unsafe { sys::now_ms() }
}

/// 내 플레이어 상태.
pub fn player() -> PlayerV1 {
    let mut p = PlayerV1::default();
    unsafe {
        sys::player(&mut p as *mut PlayerV1 as u32, core::mem::size_of::<PlayerV1>() as u32);
    }
    p
}

/// 클라 상태 (fps, cps, ping …).
pub fn client() -> ClientV1 {
    let mut c = ClientV1::default();
    unsafe {
        sys::client(&mut c as *mut ClientV1 as u32, core::mem::size_of::<ClientV1>() as u32);
    }
    c
}

#[cfg(test)]
mod tests {
    use super::__private::parse_event;
    use super::*;

    #[test]
    fn sdk_판_표기() {
        assert_eq!(SDK_VERSION, __SDK_VERSION_LIT, "매크로의 sdk 글자를 Cargo.toml version 과 같이 바꿔라");
        assert_eq!(ABI_VERSION_V4, 4);
    }

    #[test]
    fn v2_이벤트_데이터() {
        assert!(matches!(parse_event(kind::PACKET_IN, &[0x02, 9, 8]), Some(Event::PacketIn { id: 2, body: [9, 8] })));
        assert!(parse_event(kind::PACKET_IN, &[]).is_none());

        let mut d = alloc::vec::Vec::new();
        for v in [320u32, 240] {
            d.extend_from_slice(&v.to_le_bytes());
        }
        for v in [10i32, -5] {
            d.extend_from_slice(&v.to_le_bytes());
        }
        d.extend_from_slice(&0.5f32.to_le_bytes());
        assert!(matches!(
            parse_event(kind::SCREEN_DRAW, &d),
            Some(Event::ScreenDraw { gw: 320, gh: 240, mx: 10, my: -5, partial }) if partial == 0.5
        ));

        let mut m = 1i32.to_le_bytes().to_vec();
        m.push(1);
        m.extend_from_slice(&7i32.to_le_bytes());
        m.extend_from_slice(&(-8i32).to_le_bytes());
        assert!(matches!(parse_event(kind::SCREEN_MOUSE, &m), Some(Event::ScreenMouse { button: 1, down: true, x: 7, y: -8 })));

        let mut k = 30i32.to_le_bytes().to_vec();
        k.extend_from_slice(&('가' as u32).to_le_bytes());
        assert!(matches!(parse_event(kind::SCREEN_KEY, &k), Some(Event::ScreenKey { code: 30, ch: Some('가') })));
        let mut k = 1i32.to_le_bytes().to_vec();
        k.extend_from_slice(&0u32.to_le_bytes());
        assert!(matches!(parse_event(kind::SCREEN_KEY, &k), Some(Event::ScreenKey { code: 1, ch: None })));

        let mut c = 4u16.to_le_bytes().to_vec();
        c.extend_from_slice(b"chanxyz");
        assert!(matches!(parse_event(kind::CHANNEL_RECV, &c), Some(Event::ChannelRecv { channel: "chan", data: b"xyz" })));
        assert!(parse_event(kind::CHANNEL_RECV, &[9, 0, b'a']).is_none());

        assert!(matches!(parse_event(kind::SCREEN_CLOSE, &[]), Some(Event::ScreenClose)));
        assert!(matches!(parse_event(kind::OPEN_SETTINGS, &[]), Some(Event::OpenSettings)));
        assert!(parse_event(kind::WORLD, &[]).is_none());
        assert!(parse_event(99, &[]).is_none());
    }

    #[test]
    fn v3_이벤트_데이터() {
        let mut d = alloc::vec![0u8; pose::Pose::SIZE];
        d[0..4].copy_from_slice(&7i32.to_le_bytes());
        d[28..32].copy_from_slice(&0.5f32.to_le_bytes());
        assert!(matches!(parse_event(kind::POSE, &d), Some(Event::Pose(p)) if p.entity == 7 && p.swing == 0.5));
        assert!(parse_event(kind::POSE, &d[..31]).is_none());

        // B3 host.rs pump_calls 의 ModCall 배치
        let mut c = 3u16.to_le_bytes().to_vec();
        c.extend_from_slice(b"abc");
        c.extend_from_slice(&4u16.to_le_bytes());
        c.extend_from_slice(b"ping");
        c.extend_from_slice(&[1, 2]);
        // 내놓은 함수가 없으면 17 은 canonical ModReply
        modapi::set_exported(false);
        assert!(matches!(parse_event(kind::MOD_CALL, &[9, 0, 0, 0, 0, b'y']), Some(Event::ModReply { ticket: 9, code: modapi::OK, data: b"y" })));
        modapi::set_exported(true);
        assert!(matches!(parse_event(kind::MOD_CALL, &c), Some(Event::ModCall { caller: "abc", name: "ping", data: [1, 2] })));
        assert!(parse_event(kind::MOD_CALL, &c[..6]).is_none());

        // B3 call::reply_event(7, E_NO_FN, b"x") == [7,0,0,0,2,'x']
        let c = [7, 0, 0, 0, 2, b'x'];
        assert!(matches!(parse_event(kind::MOD_REPLY, &c), Some(Event::ModReply { ticket: 7, code: modapi::E_NO_FN, data: b"x" })));
        assert!(matches!(parse_event(kind::MOD_REPLY, &c[..5]), Some(Event::ModReply { ticket: 7, code: 2, data: [] })));
        assert!(parse_event(kind::MOD_REPLY, &c[..4]).is_none());

        let mut e = 7i32.to_le_bytes().to_vec();
        e.extend_from_slice(&123u32.to_le_bytes());
        e.extend_from_slice(&[1, 4]);
        e.extend_from_slice(b"wave");
        assert!(matches!(parse_event(kind::EMOTE, &e), Some(Event::Emote { entity: 7, start_tick: 123, looping: true, name: "wave" })));
        assert!(parse_event(kind::EMOTE, &e[..9]).is_none());
    }

    #[test]
    fn v5_매크로_depends_문법() {
        // 컴파일 검증: depends 인자가 붙은 mc189_mod_v5! 가 정상 전개되는지 (모듈 안에 격리)
        #[allow(dead_code)]
        mod m {
            fn c() {}
            crate::mc189_mod_v5!(
                abi = 7,
                id = "dep_demo",
                name = "의존 시험",
                version = "0.1.0",
                description = "시험",
                authors = ["shino"],
                groups = ["base"],
                depends = ["rtmdata", "extendversion@>=1.0"],
                common = c,
            );
        }
        // mc_abi 는 #[no_mangle] extern "C" 로 내보내짐
        extern "C" {
            fn mc_abi() -> u32;
        }
        assert_eq!(unsafe { mc_abi() }, 7);
    }
}
