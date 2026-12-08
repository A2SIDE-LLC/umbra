//! (v3) 콘텐츠 채널 메시지 읽기·쓰기 — docs/lanes/mods-v3-protocol.md (B3, 61b07c8) 그대로.
//!
//! 아이템·탭·창·탈것 정의는 **서버가** `gesshoku:*` 채널로 준다 — 모드가 등록하는 import 는 없다.
//! 모드는 v2 `sub::CHANNEL_RECV` 로 받은 바이트를 여기서 읽어 그리기·HUD 에 쓴다 (판정은 서버).
//! 정수는 **빅엔디안**(정품 PacketBuffer), `varint` = 정품 writeVarIntToBuffer, `str` = varint 길이 + UTF-8.
//! 모자란 바이트·한도 초과는 `None` (메시지 하나를 통째로 버린다).
use alloc::string::String;
use alloc::vec::Vec;

use crate::keys::KeyId;
use crate::sys;

/// (B3 protocol §7 `veh_key_bind`) [`crate::keys::register`] 키를 탈것 `Input.extra_keys` 비트(0~15)에 묶는다.
/// 그 키가 **실제로 눌린 동안만** 비트가 켜지고, 클라가 `gesshoku:veh` Input 으로 서버에 보낸다 (판정은 서버).
/// 같은 비트에 다시 묶으면 앞 것을 갈아 끼운다. 비트 16 이상·없는 키는 `false`.
pub fn veh_key_bind(key: KeyId, bit: u32) -> bool {
    unsafe { sys::veh_key_bind(key.0, bit) == 1 }
}

pub const CH_CONTENT: &str = "gesshoku:content";
pub const CH_VEH: &str = "gesshoku:veh";
pub const CH_COSM: &str = "gesshoku:cosm";
pub const CH_MOD: &str = "gesshoku:mod";

/// 한 메시지 최대 (protocol §5).
pub const MAX_MESSAGE: usize = 32767;

/// 빅엔디안 읽개.
pub struct Reader<'a> {
    b: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    pub fn new(b: &'a [u8]) -> Self {
        Reader { b, at: 0 }
    }
    pub fn rest(&self) -> &'a [u8] {
        &self.b[self.at..]
    }
    pub fn bytes(&mut self, n: usize) -> Option<&'a [u8]> {
        let s = self.b.get(self.at..self.at.checked_add(n)?)?;
        self.at += n;
        Some(s)
    }
    pub fn u8(&mut self) -> Option<u8> {
        Some(self.bytes(1)?[0])
    }
    pub fn i8(&mut self) -> Option<i8> {
        Some(self.u8()? as i8)
    }
    pub fn u16(&mut self) -> Option<u16> {
        let b = self.bytes(2)?;
        Some(u16::from_be_bytes([b[0], b[1]]))
    }
    pub fn i16(&mut self) -> Option<i16> {
        Some(self.u16()? as i16)
    }
    pub fn u32(&mut self) -> Option<u32> {
        let b = self.bytes(4)?;
        Some(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }
    pub fn f32(&mut self) -> Option<f32> {
        Some(f32::from_bits(self.u32()?))
    }
    pub fn f64(&mut self) -> Option<f64> {
        let b = self.bytes(8)?;
        let mut a = [0u8; 8];
        a.copy_from_slice(b);
        Some(f64::from_be_bytes(a))
    }
    /// 정품 readVarIntFromBuffer: 7비트씩, 5바이트 넘으면 실패.
    pub fn varint(&mut self) -> Option<i32> {
        let mut v: u32 = 0;
        for i in 0..5 {
            let b = self.u8()?;
            v |= ((b & 0x7F) as u32) << (7 * i);
            if b & 0x80 == 0 {
                return Some(v as i32);
            }
        }
        None
    }
    pub fn str(&mut self) -> Option<&'a str> {
        let n = self.varint()?;
        if !(0..=MAX_MESSAGE as i32).contains(&n) {
            return None;
        }
        core::str::from_utf8(self.bytes(n as usize)?).ok()
    }
    /// 목록 길이 (varint, 0..=max).
    fn count(&mut self, max: usize) -> Option<usize> {
        let n = self.varint()?;
        (0..=max as i32).contains(&n).then_some(n as usize)
    }
}

/// 빅엔디안 쓰개 (서버 흉내·시험·`gesshoku:mod` 틀 만들기).
#[derive(Default)]
pub struct Out(pub Vec<u8>);

impl Out {
    pub fn u8(&mut self, v: u8) -> &mut Self {
        self.0.push(v);
        self
    }
    pub fn u16(&mut self, v: u16) -> &mut Self {
        self.0.extend_from_slice(&v.to_be_bytes());
        self
    }
    pub fn i16(&mut self, v: i16) -> &mut Self {
        self.u16(v as u16)
    }
    pub fn u32(&mut self, v: u32) -> &mut Self {
        self.0.extend_from_slice(&v.to_be_bytes());
        self
    }
    pub fn f32(&mut self, v: f32) -> &mut Self {
        self.u32(v.to_bits())
    }
    pub fn f64(&mut self, v: f64) -> &mut Self {
        self.0.extend_from_slice(&v.to_be_bytes());
        self
    }
    pub fn varint(&mut self, v: i32) -> &mut Self {
        let mut v = v as u32;
        loop {
            if v & !0x7F == 0 {
                self.0.push(v as u8);
                return self;
            }
            self.0.push((v & 0x7F) as u8 | 0x80);
            v >>= 7;
        }
    }
    pub fn str(&mut self, s: &str) -> &mut Self {
        self.varint(s.len() as i32);
        self.0.extend_from_slice(s.as_bytes());
        self
    }
}

/// 크리에이티브 탭 하나 (TabDef).
#[derive(Clone, Debug, PartialEq)]
pub struct TabDef {
    pub id: String,
    pub title: String,
    pub icon: (i32, u16),
    pub items: Vec<(i32, u16)>,
}

/// 진행 막대 (WindowKind). 값은 S31 property = `id` (0..=1000).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowBar {
    pub id: u8,
    pub x: i16,
    pub y: i16,
    pub w: i16,
    pub h: i16,
    /// 0 → 1 ↑ 2 ← 3 ↓
    pub dir: u8,
    pub fill: u32,
    pub back: u32,
}

/// 글 줄 (WindowKind). 값은 S31 property = `128 + id`, 글에 `%d` 가 있으면 치환.
#[derive(Clone, Debug, PartialEq)]
pub struct WindowText {
    pub id: u8,
    pub x: i16,
    pub y: i16,
    pub argb: u32,
    pub default: String,
}

/// 모드 창 종류 (WindowKind). S2D windowType 이 `kind` 와 같으면 이 배치.
#[derive(Clone, Debug, PartialEq)]
pub struct WindowKind {
    pub kind: String,
    pub width: i16,
    pub height: i16,
    /// `None` = 정품 회색 틀, `Some(경로)` = 모드 PNG.
    pub bg: Option<String>,
    pub slots: Vec<(i16, i16)>,
    pub bars: Vec<WindowBar>,
    pub texts: Vec<WindowText>,
}

/// 탈것 종류 상수 (VehicleKind).
#[derive(Clone, Debug, PartialEq)]
pub struct VehicleKind {
    pub kind: String,
    pub max_speed: f32,
    pub accel: f32,
    pub brake: f32,
    pub drag: f32,
    pub turn_rate: f32,
    pub gravity: f32,
    pub step_height: f32,
    pub nextra: u8,
    pub cam_mode: u8,
}

/// `gesshoku:content` S→C.
#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    HelloAck { proto: u8, server: String, rev: u32 },
    /// 아이템 정의는 개수만 센다 (그리기·툴팁은 호스트가 한다).
    ItemDefs { replace: bool, count: usize },
    TabDefs { replace: bool, tabs: Vec<TabDef> },
    WindowKinds { replace: bool, kinds: Vec<WindowKind> },
    VehicleKinds { replace: bool, kinds: Vec<VehicleKind> },
    Reset,
}

/// `gesshoku:content` 메시지 읽기.
pub fn read_content(b: &[u8]) -> Option<Content> {
    if b.len() > MAX_MESSAGE {
        return None;
    }
    let mut r = Reader::new(b);
    let s = |x: &str| String::from(x);
    Some(match r.u8()? {
        0x00 => Content::HelloAck { proto: r.u8()?, server: s(r.str()?), rev: r.u32()? },
        0x01 => {
            let replace = r.u8()? == 1;
            let n = r.count(4096)?;
            for _ in 0..n {
                skip_item(&mut r)?;
            }
            Content::ItemDefs { replace, count: n }
        }
        0x02 => {
            let replace = r.u8()? == 1;
            let n = r.count(64)?;
            let mut tabs = Vec::with_capacity(n);
            for _ in 0..n {
                let id = s(r.str()?);
                let title = s(r.str()?);
                let icon = (r.varint()?, r.u16()?);
                let m = r.count(2048)?;
                let mut items = Vec::with_capacity(m);
                for _ in 0..m {
                    items.push((r.varint()?, r.u16()?));
                }
                tabs.push(TabDef { id, title, icon, items });
            }
            Content::TabDefs { replace, tabs }
        }
        0x03 => {
            let replace = r.u8()? == 1;
            let n = r.count(64)?;
            let mut kinds = Vec::with_capacity(n);
            for _ in 0..n {
                let kind = s(r.str()?);
                let (width, height) = (r.i16()?, r.i16()?);
                let bg_kind = r.u8()?;
                let bg_path = r.str()?;
                let bg = (bg_kind == 1).then(|| s(bg_path));
                let m = r.count(256)?;
                let mut slots = Vec::with_capacity(m);
                for _ in 0..m {
                    slots.push((r.i16()?, r.i16()?));
                }
                let mut bars = Vec::new();
                for _ in 0..r.u8()? {
                    bars.push(WindowBar {
                        id: r.u8()?,
                        x: r.i16()?,
                        y: r.i16()?,
                        w: r.i16()?,
                        h: r.i16()?,
                        dir: r.u8()?,
                        fill: r.u32()?,
                        back: r.u32()?,
                    });
                }
                let mut texts = Vec::new();
                for _ in 0..r.u8()? {
                    texts.push(WindowText { id: r.u8()?, x: r.i16()?, y: r.i16()?, argb: r.u32()?, default: s(r.str()?) });
                }
                kinds.push(WindowKind { kind, width, height, bg, slots, bars, texts });
            }
            Content::WindowKinds { replace, kinds }
        }
        0x04 => {
            let replace = r.u8()? == 1;
            let n = r.count(64)?;
            let mut kinds = Vec::with_capacity(n);
            for _ in 0..n {
                kinds.push(VehicleKind {
                    kind: s(r.str()?),
                    max_speed: r.f32()?,
                    accel: r.f32()?,
                    brake: r.f32()?,
                    drag: r.f32()?,
                    turn_rate: r.f32()?,
                    gravity: r.f32()?,
                    step_height: r.f32()?,
                    nextra: r.u8()?,
                    cam_mode: r.u8()?,
                });
            }
            Content::VehicleKinds { replace, kinds }
        }
        0x05 => Content::Reset,
        _ => return None,
    })
}

fn skip_item(r: &mut Reader<'_>) -> Option<()> {
    r.varint()?; // id
    r.str()?; // name
    r.str()?; // display
    r.u8()?; // icon_kind
    r.str()?; // icon
    r.u8()?; // max_stack
    r.u16()?; // max_damage
    for _ in 0..r.u8()? {
        r.str()?;
    }
    r.u8()?; // rarity
    Some(())
}

/// `gesshoku:veh` S→C.
#[derive(Clone, Debug, PartialEq)]
pub enum Veh {
    Bind { eid: i32, kind: String, model: String, seat: [i16; 3] },
    Unbind { eid: i32 },
    State(VehState),
}

/// 탈것 상태 (State). `seq_ack != 0` 이면 내가 탄 탈것.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VehState {
    pub eid: i32,
    pub seq_ack: u32,
    pub server_tick: u32,
    pub pos: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
    /// 블록/틱.
    pub vel: [f32; 3],
    pub on_ground: bool,
    pub extra: Vec<f32>,
}

impl VehState {
    /// 수평 속력 (블록/초).
    pub fn speed_bps(&self) -> f32 {
        let s2 = self.vel[0] * self.vel[0] + self.vel[2] * self.vel[2];
        crate::pose::sqrt(s2) * 20.0
    }
}

/// `gesshoku:veh` 메시지 읽기.
pub fn read_veh(b: &[u8]) -> Option<Veh> {
    if b.len() > MAX_MESSAGE {
        return None;
    }
    let mut r = Reader::new(b);
    Some(match r.u8()? {
        0x01 => Veh::Bind {
            eid: r.varint()?,
            kind: String::from(r.str()?),
            model: String::from(r.str()?),
            seat: [r.i16()?, r.i16()?, r.i16()?],
        },
        0x02 => Veh::Unbind { eid: r.varint()? },
        0x03 => {
            let eid = r.varint()?;
            let (seq_ack, server_tick) = (r.u32()?, r.u32()?);
            let pos = [r.f64()?, r.f64()?, r.f64()?];
            let (yaw, pitch) = (r.f32()?, r.f32()?);
            let vel = [r.f32()?, r.f32()?, r.f32()?];
            let on_ground = r.u8()? & 1 != 0;
            let mut extra = Vec::new();
            for _ in 0..r.u8()? {
                extra.push(r.f32()?);
            }
            Veh::State(VehState { eid, seq_ack, server_tick, pos, yaw, pitch, vel, on_ground, extra })
        }
        _ => return None,
    })
}

/// `gesshoku:mod` 틀 (protocol §4): `u8 0x01 · str mod_id · varint len · 바이트`.
/// 모드가 `ctl::channel_send(CH_MOD, …)` 로 보낼 때 쓴다 (서버가 REGISTER 한 경우에만 나간다).
pub fn mod_frame(mod_id: &str, data: &[u8]) -> Vec<u8> {
    let mut o = Out::default();
    o.u8(0x01).str(mod_id).varint(data.len() as i32);
    o.0.extend_from_slice(data);
    o.0
}

/// `gesshoku:mod` 틀 읽기 → (mod_id, 바이트).
pub fn read_mod_frame(b: &[u8]) -> Option<(&str, &[u8])> {
    let mut r = Reader::new(b);
    if r.u8()? != 0x01 {
        return None;
    }
    let id = r.str()?;
    let n = r.varint()?;
    Some((id, r.bytes(usize::try_from(n).ok()?)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    #[test]
    fn 바리인트는_정품과_같다() {
        for (v, want) in [(0, vec![0]), (127, vec![0x7F]), (128, vec![0x80, 1]), (300, vec![0xAC, 2]), (-1, vec![0xFF, 0xFF, 0xFF, 0xFF, 0x0F])] {
            let mut o = Out::default();
            o.varint(v);
            assert_eq!(o.0, want);
            assert_eq!(Reader::new(&o.0).varint(), Some(v));
        }
        assert_eq!(Reader::new(&[0x80, 0x80, 0x80, 0x80, 0x80, 1]).varint(), None);
    }

    #[test]
    fn 탭과_창과_탈것() {
        let mut o = Out::default();
        o.u8(0x02).u8(1).varint(1).str("demo:machines").str("기계").varint(4001).u16(0).varint(2);
        o.varint(4001).u16(0).varint(1).u16(0);
        match read_content(&o.0) {
            Some(Content::TabDefs { replace: true, tabs }) => {
                assert_eq!(tabs[0].title, "기계");
                assert_eq!(tabs[0].items, vec![(4001, 0), (1, 0)]);
            }
            x => panic!("{x:?}"),
        }
        // 한 바이트 모자라면 통째로 버림
        assert!(read_content(&o.0[..o.0.len() - 1]).is_none());

        let mut o = Out::default();
        o.u8(0x03).u8(0).varint(1).str("demo:machine").i16(176).i16(166).u8(0).str("").varint(2);
        o.i16(56).i16(35).i16(116).i16(35);
        o.u8(1).u8(0).i16(79).i16(34).i16(24).i16(17).u8(0).u32(0xFF00FF00).u32(0xFF333333);
        o.u8(1).u8(0).i16(8).i16(6).u32(0xFF404040).str("열 %d");
        match read_content(&o.0) {
            Some(Content::WindowKinds { kinds, .. }) => {
                let k = &kinds[0];
                assert_eq!((k.kind.as_str(), k.width, k.bg.clone()), ("demo:machine", 176, None));
                assert_eq!(k.slots, vec![(56, 35), (116, 35)]);
                assert_eq!(k.bars[0].w, 24);
                assert_eq!(k.texts[0].default, "열 %d");
            }
            x => panic!("{x:?}"),
        }

        let mut o = Out::default();
        o.u8(0x03).varint(77).u32(5).u32(1000).f64(1.0).f64(64.0).f64(-3.5).f32(90.0).f32(0.0);
        o.f32(0.3).f32(0.0).f32(0.4).u8(1).u8(1).f32(3000.0);
        match read_veh(&o.0) {
            Some(Veh::State(s)) => {
                assert_eq!((s.eid, s.seq_ack, s.on_ground, s.extra.clone()), (77, 5, true, vec![3000.0]));
                assert!((s.speed_bps() - 10.0).abs() < 1e-3);
            }
            x => panic!("{x:?}"),
        }
        assert!(read_veh(&[0x09]).is_none());
    }

    #[test]
    fn 모드_틀() {
        let f = mod_frame("mod_api_demo", &[1, 2, 3]);
        assert_eq!(read_mod_frame(&f), Some(("mod_api_demo", &[1u8, 2, 3][..])));
    }
}
