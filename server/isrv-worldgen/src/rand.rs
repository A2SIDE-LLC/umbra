//! java.util.Random (48비트 LCG) 정확 재현.

const MULT: i64 = 0x5DEECE66D;
const ADD: i64 = 0xB;
const MASK: i64 = (1i64 << 48) - 1;

#[derive(Clone, Debug)]
pub struct JavaRandom {
    seed: i64,
}

impl JavaRandom {
    pub fn new(seed: i64) -> Self {
        JavaRandom { seed: (seed ^ MULT) & MASK }
    }
    /// 48비트 내부 상태 그대로 (다른 java.util.Random 구현과 상태를 주고받을 때 — isrv 묘목)
    pub fn raw_state(&self) -> i64 {
        self.seed
    }
    pub fn from_raw_state(s: i64) -> Self {
        JavaRandom { seed: s & MASK }
    }
    pub fn set_seed(&mut self, seed: i64) {
        self.seed = (seed ^ MULT) & MASK;
    }
    #[inline]
    pub fn next(&mut self, bits: u32) -> i32 {
        self.seed = (self.seed.wrapping_mul(MULT).wrapping_add(ADD)) & MASK;
        ((self.seed as u64) >> (48 - bits)) as i64 as i32
    }
    #[inline]
    pub fn next_int(&mut self) -> i32 {
        self.next(32)
    }
    #[inline]
    pub fn next_int_n(&mut self, n: i32) -> i32 {
        assert!(n > 0, "bound must be positive ({n})");
        if n & n.wrapping_neg() == n {
            return ((n as i64 * self.next(31) as i64) >> 31) as i32;
        }
        loop {
            let bits = self.next(31);
            let val = bits % n;
            if bits.wrapping_sub(val).wrapping_add(n - 1) >= 0 {
                return val;
            }
        }
    }
    #[inline]
    pub fn next_long(&mut self) -> i64 {
        let hi = self.next(32) as i64;
        let lo = self.next(32) as i64;
        (hi << 32).wrapping_add(lo)
    }
    #[inline]
    pub fn next_bool(&mut self) -> bool {
        self.next(1) != 0
    }
    #[inline]
    pub fn next_float(&mut self) -> f32 {
        self.next(24) as f32 / (1u32 << 24) as f32
    }
    #[inline]
    pub fn next_double(&mut self) -> f64 {
        let a = (self.next(26) as i64) << 27;
        let b = self.next(27) as i64;
        (a + b) as f64 * (1.0 / (1u64 << 53) as f64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // 기대값은 java.util.Random 정의(LCG)로 JDK 17 에서 직접 돌려 확인한 값.
    #[test]
    fn seed_zero() {
        let mut r = JavaRandom::new(0);
        assert_eq!(r.next_int(), -1155484576);
        assert_eq!(r.next_int(), -723955400);
        let mut r = JavaRandom::new(0);
        assert_eq!(r.next_int_n(10), 0);
        assert_eq!(r.next_int_n(10), 8);
        let mut r = JavaRandom::new(42);
        assert_eq!(r.next_long(), -5025562857975149833);
        let mut r = JavaRandom::new(0);
        assert_eq!(r.next_double(), 0.730967787376657);
        let mut r = JavaRandom::new(0);
        assert_eq!(r.next_float(), 0.73096776);
    }
}
