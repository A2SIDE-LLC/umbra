//! 아주 작은 JSON 읽개 (스코어보드·탭 목록용). 숫자는 f64.
use alloc::string::String;
use alloc::vec::Vec;

#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

impl Json {
    /// 객체 필드.
    pub fn get(&self, k: &str) -> Option<&Json> {
        match self {
            Json::Obj(v) => v.iter().find(|(n, _)| n == k).map(|(_, j)| j),
            _ => None,
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Json::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Json::Num(n) => Some(*n),
            _ => None,
        }
    }
    pub fn as_i32(&self) -> Option<i32> {
        self.as_f64().map(|n| n as i32)
    }
    pub fn as_arr(&self) -> &[Json] {
        match self {
            Json::Arr(v) => v,
            _ => &[],
        }
    }
    /// 문자열 필드 (없으면 빈 문자열).
    pub fn str_of(&self, k: &str) -> String {
        self.get(k).and_then(Json::as_str).map(String::from).unwrap_or_default()
    }
}

/// 전체를 읽는다. 깨졌거나 뒤에 쓰레기가 있으면 `None`.
pub fn parse(s: &str) -> Option<Json> {
    let mut p = P { b: s.as_bytes(), i: 0 };
    let v = p.value(0)?;
    p.ws();
    (p.i == p.b.len()).then_some(v)
}

struct P<'a> {
    b: &'a [u8],
    i: usize,
}

impl P<'_> {
    fn ws(&mut self) {
        while self.i < self.b.len() && matches!(self.b[self.i], b' ' | b'\t' | b'\n' | b'\r') {
            self.i += 1;
        }
    }
    fn peek(&self) -> Option<u8> {
        self.b.get(self.i).copied()
    }
    fn eat(&mut self, c: u8) -> bool {
        self.ws();
        if self.peek() == Some(c) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn lit(&mut self, w: &[u8], v: Json) -> Option<Json> {
        if self.b[self.i..].starts_with(w) {
            self.i += w.len();
            Some(v)
        } else {
            None
        }
    }
    fn value(&mut self, depth: u32) -> Option<Json> {
        if depth > 32 {
            return None;
        }
        self.ws();
        match self.peek()? {
            b'{' => {
                self.i += 1;
                let mut v = Vec::new();
                if self.eat(b'}') {
                    return Some(Json::Obj(v));
                }
                loop {
                    self.ws();
                    let k = self.string()?;
                    if !self.eat(b':') {
                        return None;
                    }
                    v.push((k, self.value(depth + 1)?));
                    if self.eat(b',') {
                        continue;
                    }
                    return self.eat(b'}').then_some(Json::Obj(v));
                }
            }
            b'[' => {
                self.i += 1;
                let mut v = Vec::new();
                if self.eat(b']') {
                    return Some(Json::Arr(v));
                }
                loop {
                    v.push(self.value(depth + 1)?);
                    if self.eat(b',') {
                        continue;
                    }
                    return self.eat(b']').then_some(Json::Arr(v));
                }
            }
            b'"' => self.string().map(Json::Str),
            b't' => self.lit(b"true", Json::Bool(true)),
            b'f' => self.lit(b"false", Json::Bool(false)),
            b'n' => self.lit(b"null", Json::Null),
            _ => self.number(),
        }
    }
    /// 숫자. core 의 f64 파서는 wasm 에서 30KB 가 넘어서 손으로 읽는다 (정수는 2^53 까지 정확,
    /// 소수·지수는 곱셈으로 — 마지막 자리 반올림이 다를 수 있음).
    fn number(&mut self) -> Option<Json> {
        let neg = self.peek() == Some(b'-');
        if neg {
            self.i += 1;
        }
        let digits = |p: &mut Self| {
            let (mut v, mut n) = (0f64, 0i32);
            while let Some(c @ b'0'..=b'9') = p.peek() {
                v = v * 10.0 + (c - b'0') as f64;
                n += 1;
                p.i += 1;
            }
            (v, n)
        };
        let (mut v, n) = digits(self);
        if n == 0 {
            return None;
        }
        if self.peek() == Some(b'.') {
            self.i += 1;
            let (f, k) = digits(self);
            if k == 0 {
                return None;
            }
            v += f / pow10(k);
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.i += 1;
            let eneg = self.peek() == Some(b'-');
            if matches!(self.peek(), Some(b'-' | b'+')) {
                self.i += 1;
            }
            let (e, k) = digits(self);
            if k == 0 {
                return None;
            }
            let e = (e as i32).min(400);
            v = if eneg { v / pow10(e) } else { v * pow10(e) };
        }
        Some(Json::Num(if neg { -v } else { v }))
    }
    fn hex4(&mut self) -> Option<u32> {
        let t = self.b.get(self.i..self.i + 4)?;
        self.i += 4;
        u32::from_str_radix(core::str::from_utf8(t).ok()?, 16).ok()
    }
    fn string(&mut self) -> Option<String> {
        if self.peek()? != b'"' {
            return None;
        }
        self.i += 1;
        let mut out: Vec<u8> = Vec::new();
        loop {
            let c = self.peek()?;
            self.i += 1;
            match c {
                b'"' => return String::from_utf8(out).ok(),
                b'\\' => {
                    let e = self.peek()?;
                    self.i += 1;
                    let ch = match e {
                        b'"' => '"',
                        b'\\' => '\\',
                        b'/' => '/',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        b'u' => {
                            let mut u = self.hex4()?;
                            if (0xD800..0xDC00).contains(&u) && self.b[self.i..].starts_with(b"\\u") {
                                self.i += 2;
                                let lo = self.hex4()?;
                                u = 0x10000 + ((u - 0xD800) << 10) + (lo.wrapping_sub(0xDC00) & 0x3FF);
                            }
                            char::from_u32(u).unwrap_or('\u{FFFD}')
                        }
                        _ => return None,
                    };
                    let mut tmp = [0u8; 4];
                    out.extend_from_slice(ch.encode_utf8(&mut tmp).as_bytes());
                }
                _ => out.push(c),
            }
        }
    }
}

fn pow10(n: i32) -> f64 {
    let mut r = 1.0;
    for _ in 0..n {
        r *= 10.0;
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 스코어보드_모양() {
        let j = parse(r#"{"title":"§e§lBED WARS","lines":[{"text":"§cR §fRed: §a✔","score":7},{"text":"","score":-3}]}"#).unwrap();
        assert_eq!(j.str_of("title"), "§e§lBED WARS");
        let l = j.get("lines").unwrap().as_arr();
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].str_of("text"), "§cR §fRed: §a✔");
        assert_eq!(l[0].get("score").unwrap().as_i32(), Some(7));
        assert_eq!(l[1].get("score").unwrap().as_i32(), Some(-3));
    }

    #[test]
    fn 이스케이프와_숫자() {
        let j = parse(r#" [ "a\"b\\c\n§😀", 1.5, -2e2, 3E-1, true, false, null, {} ] "#).unwrap();
        let a = j.as_arr();
        assert_eq!(a[0].as_str(), Some("a\"b\\c\n§😀"));
        assert_eq!(a[1].as_f64(), Some(1.5));
        assert_eq!(a[2].as_f64(), Some(-200.0));
        assert!((a[3].as_f64().unwrap() - 0.3).abs() < 1e-12);
        assert_eq!(a[4], Json::Bool(true));
        assert_eq!(a[6], Json::Null);
        assert_eq!(a[7], Json::Obj(Vec::new()));
    }

    #[test]
    fn 깨진_것은_none() {
        for s in ["", "{", "[1,]", "{\"a\" 1}", "\"abc", "1 2", "-", "1.", "{\"a\":1,}"] {
            assert!(parse(s).is_none(), "{s}");
        }
    }
}

/// 아주 작은 JSON 쓰개 (v3 아이템·탭·창 정의용). 숫자는 정수만 — 실수 포맷 코드를 안 끌어온다.
#[derive(Default)]
pub struct Writer {
    s: String,
    comma: bool,
}

impl Writer {
    pub fn new() -> Self {
        Self::default()
    }
    fn sep(&mut self) {
        if self.comma {
            self.s.push(',');
        }
        self.comma = true;
    }
    pub fn obj(&mut self) -> &mut Self {
        self.sep();
        self.s.push('{');
        self.comma = false;
        self
    }
    pub fn arr(&mut self) -> &mut Self {
        self.sep();
        self.s.push('[');
        self.comma = false;
        self
    }
    pub fn end_obj(&mut self) -> &mut Self {
        self.s.push('}');
        self.comma = true;
        self
    }
    pub fn end_arr(&mut self) -> &mut Self {
        self.s.push(']');
        self.comma = true;
        self
    }
    /// 객체 키. 다음 값 앞에 쉼표를 넣지 않는다.
    pub fn key(&mut self, k: &str) -> &mut Self {
        self.str(k);
        self.s.push(':');
        self.comma = false;
        self
    }
    pub fn str(&mut self, v: &str) -> &mut Self {
        self.sep();
        self.s.push('"');
        for c in v.chars() {
            match c {
                '"' => self.s.push_str("\\\""),
                '\\' => self.s.push_str("\\\\"),
                '\n' => self.s.push_str("\\n"),
                c if (c as u32) < 0x20 => {
                    self.s.push_str("\\u00");
                    let h = b"0123456789abcdef";
                    self.s.push(h[(c as usize) >> 4] as char);
                    self.s.push(h[(c as usize) & 15] as char);
                }
                c => self.s.push(c),
            }
        }
        self.s.push('"');
        self
    }
    pub fn int(&mut self, v: i64) -> &mut Self {
        self.sep();
        if v < 0 {
            self.s.push('-');
        }
        let mut n = v.unsigned_abs();
        let mut d = [0u8; 20];
        let mut i = d.len();
        loop {
            i -= 1;
            d[i] = b'0' + (n % 10) as u8;
            n /= 10;
            if n == 0 {
                break;
            }
        }
        for &c in &d[i..] {
            self.s.push(c as char);
        }
        self
    }
    /// 실수 — 소수 셋째 자리에서 반올림, 뒤 0 은 뺀다 (core 의 실수 포맷을 안 끌어온다).
    pub fn num(&mut self, v: f32) -> &mut Self {
        let t = v as f64 * 1000.0;
        let m = if t >= 0.0 { (t + 0.5) as i64 } else { (t - 0.5) as i64 };
        let (int, mut frac) = (m.unsigned_abs() / 1000, m.unsigned_abs() % 1000);
        self.sep();
        if m < 0 {
            self.s.push('-');
        }
        self.comma = false;
        self.int(int as i64);
        if frac != 0 {
            self.s.push('.');
            let mut digits = 3;
            while frac % 10 == 0 {
                frac /= 10;
                digits -= 1;
            }
            let mut d = [b'0'; 3];
            for i in (0..digits).rev() {
                d[i] = b'0' + (frac % 10) as u8;
                frac /= 10;
            }
            for &c in &d[..digits] {
                self.s.push(c as char);
            }
        }
        self
    }
    pub fn bool(&mut self, v: bool) -> &mut Self {
        self.sep();
        self.s.push_str(if v { "true" } else { "false" });
        self
    }
    pub fn finish(self) -> String {
        self.s
    }
    pub fn as_str(&self) -> &str {
        &self.s
    }
}

#[cfg(test)]
mod writer_tests {
    use super::*;

    #[test]
    fn 쓰고_다시_읽기() {
        let mut w = Writer::new();
        w.obj().key("name").str("기계 \"A\"").key("n").int(-120).key("ok").bool(true);
        w.key("xs").arr().int(1).int(0).arr().int(2).end_arr().end_arr();
        w.key("o").obj().end_obj().end_obj();
        let s = w.finish();
        assert_eq!(s, r#"{"name":"기계 \"A\"","n":-120,"ok":true,"xs":[1,0,[2]],"o":{}}"#);
        let j = parse(&s).unwrap();
        assert_eq!(j.get("name").and_then(Json::as_str), Some("기계 \"A\""));
        assert_eq!(j.get("n").and_then(Json::as_i32), Some(-120));
        assert_eq!(j.get("xs").unwrap().as_arr().len(), 3);

        let mut w = Writer::new();
        w.arr().num(0.0).num(-0.25).num(10.5).num(1.0625).num(-0.0004).num(0.05).num(-12.0).end_arr();
        assert_eq!(w.finish(), "[0,-0.25,10.5,1.063,0,0.05,-12]");
    }
}
