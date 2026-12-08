//! java.util.Random 그대로 (인챈트 테이블 미리보기·화살 흔들림처럼 정품과 같은 수열이 필요한 곳).

#[derive(Clone)]
pub struct JRandom {
    seed: i64,
    next_gaussian: Option<f64>,
}

const MUL: i64 = 0x5DEECE66D;
const MASK: i64 = (1 << 48) - 1;

impl JRandom {
    pub fn new(seed: i64) -> JRandom {
        JRandom { seed: (seed ^ MUL) & MASK, next_gaussian: None }
    }
    pub fn set_seed(&mut self, seed: i64) {
        self.seed = (seed ^ MUL) & MASK;
        self.next_gaussian = None;
    }
    fn next(&mut self, bits: u32) -> i32 {
        self.seed = (self.seed.wrapping_mul(MUL).wrapping_add(0xB)) & MASK;
        (self.seed >> (48 - bits)) as i32
    }
    pub fn next_int(&mut self) -> i32 {
        self.next(32)
    }
    /// nextLong() = ((long) next(32) << 32) + next(32)
    pub fn next_long(&mut self) -> i64 {
        let hi = self.next(32) as i64;
        let lo = self.next(32) as i64;
        (hi << 32).wrapping_add(lo)
    }
    /// nextInt(bound), bound > 0
    pub fn next_int_n(&mut self, n: i32) -> i32 {
        assert!(n > 0);
        if n & (-n) == n {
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
    pub fn next_float(&mut self) -> f32 {
        self.next(24) as f32 / (1 << 24) as f32
    }
    pub fn next_double(&mut self) -> f64 {
        (((self.next(26) as i64) << 27) + self.next(27) as i64) as f64 * (1.0 / (1i64 << 53) as f64)
    }
    pub fn next_bool(&mut self) -> bool {
        self.next(1) != 0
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
                // StrictMath.sqrt/log — sqrt 는 IEEE 정확, log 는 fdlibm (Rust ln 과 마지막 비트가 다를 수 있음: 미확인)
                let m = (-2.0 * s.ln() / s).sqrt();
                self.next_gaussian = Some(v2 * m);
                return v1 * m;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn java_random_known_values() {
        // 값은 JDK java.util.Random 으로 낸 것
        let mut r = JRandom::new(42);
        assert_eq!(r.next_int(), -1170105035);
        assert_eq!(r.next_int_n(10), 3);
        let mut r = JRandom::new(0);
        assert_eq!(r.next_int_n(100), 60);
        assert_eq!(r.next_int_n(7), 2);
        let mut r = JRandom::new(5);
        assert_eq!(r.next_float(), 0.73051983);
        assert_eq!(r.next_double(), 0.17660208177951575);
        assert_eq!(r.next_gaussian(), 0.1429202720500961);
        assert_eq!(r.next_gaussian(), 0.5687440851635789);
        assert!(r.next_bool());
    }
}
