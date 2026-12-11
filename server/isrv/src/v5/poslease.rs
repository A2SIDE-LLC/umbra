//! ---- eng3 ---- 클라 자리 허락 (서버 모드 → 그 플레이어 클라). 원본 SBW DeployedWeaponHandler 의 삼각대 거치처럼
//! 「클라가 제 몸 자리를 정하는」 상태를 서버 모드가 연다: 가운데 `at`·반지름 `r` 공 안에서만 클라 모드의 `mc.pos_set` 이 먹는다.
//! r ≤ 0 이면 닫음. 클라는 접속이 끊기거나 리스폰·차원 이동하면 스스로 닫는다.
//!
//! S3F `gesshoku:posl`: x·y·z f64be · r f32be (28 바이트).

/// 채널 이름
pub const CH_POS_LEASE: &str = "gesshoku:posl";
/// 반지름 상한 (블록). 거치·좌석 궤도처럼 몸 둘레 몇 칸만 — 긴 순간이동 길이 되지 않게
pub const MAX_R: f32 = 4.0;

/// 열린 허락
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lease {
    pub at: [f64; 3],
    pub r: f32,
}

impl Lease {
    /// 이 자리가 공 안인가 (경계 포함)
    pub fn allows(&self, p: [f64; 3]) -> bool {
        p.iter().all(|v| v.is_finite()) && {
            let d = (0..3).map(|i| (p[i] - self.at[i]).powi(2)).sum::<f64>();
            d <= (self.r as f64) * (self.r as f64)
        }
    }
}

/// 보낼 바이트. r 은 0..MAX_R 로 자르고, 0 이하·유한하지 않으면 닫음(0)
pub fn encode(at: [f64; 3], r: f32) -> [u8; 28] {
    let r = if r.is_finite() && r > 0.0 { r.min(MAX_R) } else { 0.0 };
    let mut b = [0u8; 28];
    for (i, v) in at.iter().enumerate() {
        b[i * 8..i * 8 + 8].copy_from_slice(&v.to_be_bytes());
    }
    b[24..28].copy_from_slice(&r.to_be_bytes());
    b
}

/// 받은 바이트 → Some(Some(허락)) 열림 · Some(None) 닫음 · None 틀린 꼴
pub fn decode(d: &[u8]) -> Option<Option<Lease>> {
    if d.len() != 28 {
        return None;
    }
    let f = |i: usize| f64::from_be_bytes(d[i * 8..i * 8 + 8].try_into().unwrap());
    let at = [f(0), f(1), f(2)];
    let r = f32::from_be_bytes(d[24..28].try_into().unwrap());
    if !at.iter().all(|v| v.is_finite()) || !r.is_finite() {
        return None;
    }
    Some((r > 0.0).then_some(Lease { at, r: r.min(MAX_R) }))
}

/// 그 플레이어에게 보낼 S3F
pub fn packet(at: [f64; 3], r: f32) -> crate::proto::Out {
    let mut o = crate::proto::Out::id(0x3F);
    o.string(CH_POS_LEASE).bytes(&encode(at, r));
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 왕복과_자르기() {
        let l = decode(&encode([1.5, 64.0, -3.25], 1.0)).unwrap().unwrap();
        assert_eq!(l, Lease { at: [1.5, 64.0, -3.25], r: 1.0 });
        assert!(l.allows([2.5, 64.0, -3.25]), "경계 포함");
        assert!(!l.allows([2.6, 64.0, -3.25]));
        assert!(!l.allows([f64::NAN, 64.0, 0.0]));
        assert_eq!(decode(&encode([0.0; 3], 100.0)).unwrap().unwrap().r, MAX_R, "상한 4");
        assert_eq!(decode(&encode([0.0; 3], 0.0)), Some(None), "0 = 닫음");
        assert_eq!(decode(&encode([0.0; 3], f32::NAN)), Some(None));
        assert_eq!(decode(&[0u8; 27]), None);
    }
}
