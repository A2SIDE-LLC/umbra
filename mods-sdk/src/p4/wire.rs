//! P4 판 1 공통 바이트. SDK·두 호스트가 같은 소스를 사용한다.
extern crate alloc;
use alloc::vec::Vec;
pub const MAX_DATA: usize = 16 * 1024;
pub const MAX_DEPTH: usize = 8;
pub const BAD: i32 = -1;
pub const MISSING: i32 = -2;
pub const DEPTH: i32 = -3;
pub const CYCLE: i32 = -4;
pub const READ_ONLY: i32 = -5;
pub const FAILED: i32 = -6;
pub const BUDGET: i32 = -7;
pub mod kind {
    pub const ENERGY_OFFER: u32 = 1;
    pub const ENERGY_EXTRACT: u32 = 2;
    pub const ENERGY_STORED: u32 = 3;
    pub const ENERGY_CAPACITY: u32 = 4;
    pub const ITEM_INSERT: u32 = 5;
    pub const ITEM_EXTRACT: u32 = 6;
    pub const ITEM_SLOTS: u32 = 7;
    // 액체 구현은 P8 이후. 이 번호는 예약만 한다.
    pub const FLUID_FILL: u32 = 8;
    pub const FLUID_DRAIN: u32 = 9;
}
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Down = 0,
    Up = 1,
    North = 2,
    South = 3,
    West = 4,
    East = 5,
}
impl Side {
    pub fn from_byte(n: u8) -> Option<Self> {
        Some(match n {
            0 => Self::Down,
            1 => Self::Up,
            2 => Self::North,
            3 => Self::South,
            4 => Self::West,
            5 => Self::East,
            _ => return None,
        })
    }
    pub fn opposite(self) -> Self {
        Self::from_byte(self as u8 ^ 1).unwrap()
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pos {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    pub pos: Pos,
    pub side: Side,
}
impl Target {
    pub fn encode(self) -> Vec<u8> {
        let mut b = Vec::with_capacity(13);
        for n in [self.pos.x, self.pos.y, self.pos.z] {
            b.extend_from_slice(&n.to_le_bytes());
        }
        b.push(self.side as u8);
        b
    }
    pub fn decode(b: &[u8]) -> Option<Self> {
        if b.len() < 13 {
            return None;
        }
        Some(Self {
            pos: Pos {
                x: i32::from_le_bytes(b[0..4].try_into().ok()?),
                y: i32::from_le_bytes(b[4..8].try_into().ok()?),
                z: i32::from_le_bytes(b[8..12].try_into().ok()?),
            },
            side: Side::from_byte(b[12])?,
        })
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EnergyRequest {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub side: Side,
    pub amount: u64,
    pub simulate: bool,
}
impl EnergyRequest {
    pub const SIZE: usize = 22;
    pub fn encode(self) -> [u8; 22] {
        let mut b = [0; 22];
        b[..13].copy_from_slice(
            &Target {
                pos: Pos {
                    x: self.x,
                    y: self.y,
                    z: self.z,
                },
                side: self.side,
            }
            .encode(),
        );
        b[13..21].copy_from_slice(&self.amount.to_le_bytes());
        b[21] = self.simulate as u8;
        b
    }
    pub fn decode(b: &[u8]) -> Option<Self> {
        if b.len() != 22 || b[21] > 1 {
            return None;
        }
        let t = Target::decode(b)?;
        Some(Self {
            x: t.pos.x,
            y: t.pos.y,
            z: t.pos.z,
            side: t.side,
            amount: u64::from_le_bytes(b[13..21].try_into().ok()?),
            simulate: b[21] == 1,
        })
    }
}
/// 기존 id/count/damage 표현에 손실 없는 원본 NBT를 더한다.
/// nbt: 비압축 정품 named TAG_Compound (type=10, 이름 길이 BE, payload), 없음은 빈 Vec.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct P4Stack {
    pub id: i16,
    pub count: u8,
    pub damage: i16,
    pub nbt: Vec<u8>,
}
impl P4Stack {
    pub fn encode(&self) -> Option<Vec<u8>> {
        if self.id < 0
            || self.count > 127
            || (self.id == 0) != (self.count == 0)
            || (self.id == 0 && (self.damage != 0 || !self.nbt.is_empty()))
            || self.nbt.len() > MAX_DATA - 32
            || (!self.nbt.is_empty() && !valid_nbt(&self.nbt))
        {
            return None;
        }
        let mut b = Vec::new();
        b.extend_from_slice(&self.id.to_le_bytes());
        b.push(self.count);
        b.extend_from_slice(&self.damage.to_le_bytes());
        b.extend_from_slice(&(self.nbt.len() as u32).to_le_bytes());
        b.extend_from_slice(&self.nbt);
        Some(b)
    }
    pub fn decode(b: &[u8]) -> Option<Self> {
        if b.len() < 9 {
            return None;
        }
        let n = u32::from_le_bytes(b[5..9].try_into().ok()?) as usize;
        if n != b.len() - 9 {
            return None;
        }
        let s = Self {
            id: i16::from_le_bytes(b[..2].try_into().ok()?),
            count: b[2],
            damage: i16::from_le_bytes(b[3..5].try_into().ok()?),
            nbt: b[9..].to_vec(),
        };
        s.encode()?;
        Some(s)
    }
}
/// 호스트가 호출 전에 검사. 반환 bool은 조회/simulate인지다.
pub fn validate(k: u32, b: &[u8]) -> Option<(Target, bool)> {
    if b.len() > MAX_DATA {
        return None;
    }
    let t = Target::decode(b)?;
    let read = match k {
        1 | 2 => EnergyRequest::decode(b)?.simulate,
        3 | 4 | 7 if b.len() == 13 => true,
        5 if b.len() >= 23 && b[13] <= 1 => {
            P4Stack::decode(&b[14..])?;
            b[13] == 1
        }
        6 if b.len() == 19 && b[18] <= 1 && b[17] <= 127 => b[18] == 1,
        _ => return None,
    };
    Some((t, read))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn energy_roundtrip_and_invalid() {
        let r = EnergyRequest {
            x: -2,
            y: 255,
            z: i32::MIN,
            side: Side::East,
            amount: u64::MAX,
            simulate: true,
        };
        let mut b = r.encode();
        assert_eq!(&b[..4], &[254, 255, 255, 255]);
        assert_eq!(EnergyRequest::decode(&b), Some(r));
        for n in 0..22 {
            assert!(EnergyRequest::decode(&b[..n]).is_none());
        }
        b[12] = 6;
        assert!(EnergyRequest::decode(&b).is_none());
        b[12] = 5;
        b[21] = 2;
        assert!(EnergyRequest::decode(&b).is_none());
    }
    #[test]
    fn stack_preserves_named_nbt() {
        let s = P4Stack {
            id: 276,
            count: 1,
            damage: 17,
            nbt: alloc::vec![10, 0, 0, 8, 0, 1, b'x', 0, 3, b'a', b'b', b'c', 0],
        };
        let b = s.encode().unwrap();
        assert_eq!(P4Stack::decode(&b), Some(s));
        for n in 0..b.len() {
            assert!(P4Stack::decode(&b[..n]).is_none());
        }
        assert_eq!(
            P4Stack::decode(&P4Stack::default().encode().unwrap()),
            Some(P4Stack::default())
        );
    }
}

/// 정품 dn/du/dx의 비압축 named Compound. 문자열은 modified UTF-8 원본을 보존한다.
/// 길이·종류·끝·깊이를 검사하며 파싱한 태그를 재직렬화하지 않는다.
pub fn valid_nbt(b: &[u8]) -> bool {
    struct Scan<'a> {
        b: &'a [u8],
        i: usize,
        n: usize,
    }
    impl Scan<'_> {
        fn take(&mut self, n: usize) -> Option<&[u8]> {
            let end = self.i.checked_add(n)?;
            let b = self.b.get(self.i..end)?;
            self.i = end;
            Some(b)
        }
        fn byte(&mut self) -> Option<u8> {
            Some(self.take(1)?[0])
        }
        fn text(&mut self) -> Option<()> {
            let n = u16::from_be_bytes(self.take(2)?.try_into().ok()?) as usize;
            self.take(n)?;
            Some(())
        }
        fn count(&mut self) -> Option<usize> {
            let n = i32::from_be_bytes(self.take(4)?.try_into().ok()?);
            usize::try_from(n).ok()
        }
        fn tag(&mut self, k: u8, d: u8) -> Option<()> {
            if d > 64 || self.n >= MAX_DATA {
                return None;
            }
            self.n += 1;
            match k {
                1 => {
                    self.take(1)?;
                }
                2 => {
                    self.take(2)?;
                }
                3 | 5 => {
                    self.take(4)?;
                }
                4 | 6 => {
                    self.take(8)?;
                }
                7 | 11 => {
                    let n = self.count()?.checked_mul(if k == 7 { 1 } else { 4 })?;
                    self.take(n)?;
                }
                8 => self.text()?,
                9 => {
                    let kind = self.byte()?;
                    let n = self.count()?;
                    if n > MAX_DATA || kind > 11 || (kind == 0 && n != 0) {
                        return None;
                    }
                    for _ in 0..n {
                        self.tag(kind, d + 1)?;
                    }
                }
                10 => loop {
                    let kind = self.byte()?;
                    if kind == 0 {
                        break;
                    }
                    self.text()?;
                    self.tag(kind, d + 1)?;
                },
                _ => return None,
            }
            Some(())
        }
    }
    let mut s = Scan { b, i: 0, n: 0 };
    let ok = (|| {
        if s.byte()? != 10 {
            return None;
        }
        s.text()?;
        s.tag(10, 0)
    })();
    ok.is_some() && s.i == b.len()
}
