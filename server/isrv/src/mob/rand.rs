//! java.util.Random 그대로 (48비트 LCG). 몹마다 정품처럼 자기 Random 을 하나씩 든다 (pk.V).
//! 같은 씨앗이면 같은 수열 — AI 단위 시험을 결정적으로 돌리는 데 쓴다.

#[derive(Clone, Debug)]
pub struct JRand {
    seed: u64,
    next_gaussian: Option<f64>,
}

const MUL: u64 = 0x5DEECE66D;
const MASK: u64 = (1 << 48) - 1;

impl JRand {
    pub fn new(seed: i64) -> JRand {
        JRand { seed: (seed as u64 ^ MUL) & MASK, next_gaussian: None }
    }
    /// 48비트 내부 상태 (isrv-worldgen JavaRandom 과 주고받기)
    pub fn raw_state(&self) -> i64 {
        self.seed as i64
    }
    pub fn set_raw_state(&mut self, s: i64) {
        self.seed = s as u64 & MASK;
        self.next_gaussian = None;
    }
    pub fn set_seed(&mut self, seed: i64) {
        self.seed = (seed as u64 ^ MUL) & MASK;
        self.next_gaussian = None;
    }
    fn next(&mut self, bits: u32) -> i32 {
        self.seed = (self.seed.wrapping_mul(MUL).wrapping_add(0xB)) & MASK;
        (self.seed >> (48 - bits)) as i64 as i32
    }
    pub fn next_int(&mut self) -> i32 {
        self.next(32)
    }
    /// nextInt(bound): bound <= 0 이면 정품은 예외 — 여기선 0
    pub fn next_int_n(&mut self, bound: i32) -> i32 {
        if bound <= 0 {
            return 0;
        }
        if bound & (-bound) == bound {
            return ((bound as i64 * self.next(31) as i64) >> 31) as i32;
        }
        loop {
            let bits = self.next(31);
            let val = bits % bound;
            if bits.wrapping_sub(val).wrapping_add(bound - 1) >= 0 {
                return val;
            }
        }
    }
    pub fn next_long(&mut self) -> i64 {
        ((self.next(32) as i64) << 32).wrapping_add(self.next(32) as i64)
    }
    pub fn next_bool(&mut self) -> bool {
        self.next(1) != 0
    }
    pub fn next_float(&mut self) -> f32 {
        self.next(24) as f32 / (1 << 24) as f32
    }
    pub fn next_double(&mut self) -> f64 {
        (((self.next(26) as i64) << 27) + self.next(27) as i64) as f64 * (1.0 / (1i64 << 53) as f64)
    }
    pub fn next_gaussian(&mut self) -> f64 {
        if let Some(g) = self.next_gaussian.take() {
            return g;
        }
        loop {
            let v1 = 2.0 * self.next_double() - 1.0;
            let v2 = 2.0 * self.next_double() - 1.0;
            let s = v1 * v1 + v2 * v2;
            if s < 1.0 && s != 0.0 {
                let m = (-2.0 * s.ln() / s).sqrt();
                self.next_gaussian = Some(v2 * m);
                return v1 * m;
            }
        }
    }
}

/// MathHelper.getRandomIntegerInRange (ns.a(Random, int, int))
pub fn int_range(r: &mut JRand, min: i32, max: i32) -> i32 {
    if min >= max {
        min
    } else {
        r.next_int_n(max - min + 1) + min
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn java_random_matches() {
        // 기대값은 JDK 17 java.util.Random 으로 뽑음
        let mut r = JRand::new(42);
        assert_eq!(r.next_int(), -1170105035);
        assert_eq!(r.next_int_n(10), 3);
        assert_eq!(r.next_int_n(7), 6);
        assert_eq!(r.next_float(), 0.0479393);
        assert!((r.next_gaussian() - -0.9498666368908959).abs() < 1e-15);
        assert!((r.next_gaussian() - -1.1069902863993377).abs() < 1e-15);
        let mut r = JRand::new(0);
        assert_eq!(r.next_long(), -4962768465676381896);
        let mut r = JRand::new(1);
        assert!((r.next_double() - 0.7308781907032909).abs() < 1e-15);
        assert!(!r.next_bool());
    }
}
