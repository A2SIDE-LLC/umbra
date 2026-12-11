//! brigadier StringReader (com.mojang.brigadier.StringReader — 1.16.5 이 쓰는 brigadier 1.0.17) 와
//! CommandSyntaxException·BuiltInExceptions (1.16.5 정품은 dc 가 BrigadierExceptions 를 번역 키로 바꾼다 — en_us.json 의 parsing.*·argument.*·command.*).
//! 글자 단위는 Java char 대신 유니코드 문자 (보조 평면 글자만 cursor 가 다를 수 있다 — 미확인).

use serde_json::{json, Value};

/// CommandSyntaxException: 번역 성분 + (입력, 커서). 실행 중 던진 것은 입력이 없다 (커서 -1 → 문맥 줄 없음)
#[derive(Clone, Debug)]
pub struct CmdErr {
    pub msg: Value,
    pub ctx: Option<(String, usize)>,
}

impl CmdErr {
    /// 실행 중 오류 (SimpleCommandExceptionType.create() — 입력 없음)
    pub fn new(key: &str, args: &[Value]) -> CmdErr {
        CmdErr { msg: tr(key, args), ctx: None }
    }
    /// 읽는 중 오류 (createWithContext(reader))
    pub fn at(key: &str, args: &[Value], r: &Reader) -> CmdErr {
        CmdErr { msg: tr(key, args), ctx: Some((r.s.iter().collect(), r.cursor)) }
    }
    /// 성분 그대로 (CommandRuntimeException cz 등)
    pub fn raw(msg: Value) -> CmdErr {
        CmdErr { msg, ctx: None }
    }
    pub fn key(&self) -> &str {
        self.msg["translate"].as_str().unwrap_or("")
    }
}

pub fn tr(key: &str, args: &[Value]) -> Value {
    if args.is_empty() {
        json!({ "translate": key })
    } else {
        json!({ "translate": key, "with": args })
    }
}

pub fn s(v: impl ToString) -> Value {
    Value::String(v.to_string())
}

#[derive(Clone, Debug)]
pub struct Reader {
    pub s: Vec<char>,
    pub cursor: usize,
}

impl Reader {
    pub fn new(s: &str) -> Reader {
        Reader { s: s.chars().collect(), cursor: 0 }
    }
    pub fn string(&self) -> String {
        self.s.iter().collect()
    }
    pub fn remaining(&self) -> String {
        self.s[self.cursor.min(self.s.len())..].iter().collect()
    }
    pub fn read_slice(&self, from: usize) -> String {
        self.s[from..self.cursor].iter().collect()
    }
    pub fn can_read_n(&self, n: usize) -> bool {
        self.cursor + n <= self.s.len()
    }
    pub fn can_read(&self) -> bool {
        self.can_read_n(1)
    }
    pub fn peek(&self) -> char {
        self.s[self.cursor]
    }
    pub fn peek_at(&self, off: usize) -> char {
        self.s[self.cursor + off]
    }
    pub fn read(&mut self) -> char {
        let c = self.s[self.cursor];
        self.cursor += 1;
        c
    }
    pub fn skip(&mut self) {
        self.cursor += 1;
    }
    pub fn skip_ws(&mut self) {
        while self.can_read() && self.peek().is_whitespace() {
            self.skip();
        }
    }
    pub fn number_char(c: char) -> bool {
        c.is_ascii_digit() || c == '.' || c == '-'
    }
    pub fn quote(c: char) -> bool {
        c == '"' || c == '\''
    }
    /// isAllowedInUnquotedString: 0-9 A-Z a-z _ - . +
    pub fn unquoted_char(c: char) -> bool {
        c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '+')
    }
    fn number_slice(&mut self) -> String {
        let start = self.cursor;
        while self.can_read() && Self::number_char(self.peek()) {
            self.skip();
        }
        self.read_slice(start)
    }
    pub fn read_int(&mut self) -> Result<i32, CmdErr> {
        let start = self.cursor;
        let n = self.number_slice();
        if n.is_empty() {
            return Err(CmdErr::at("parsing.int.expected", &[], self));
        }
        match n.parse::<i32>() {
            Ok(v) => Ok(v),
            Err(_) => {
                self.cursor = start;
                Err(CmdErr::at("parsing.int.invalid", &[s(&n)], self))
            }
        }
    }
    pub fn read_long(&mut self) -> Result<i64, CmdErr> {
        let start = self.cursor;
        let n = self.number_slice();
        if n.is_empty() {
            return Err(CmdErr::at("parsing.long.expected", &[], self));
        }
        n.parse::<i64>().map_err(|_| {
            self.cursor = start;
            CmdErr::at("parsing.long.invalid", &[s(&n)], self)
        })
    }
    /// Double.parseDouble 에 맞는 꼴 (숫자·점·빼기만 읽으므로 지수·NaN 은 안 온다)
    pub fn read_double(&mut self) -> Result<f64, CmdErr> {
        let start = self.cursor;
        let n = self.number_slice();
        if n.is_empty() {
            return Err(CmdErr::at("parsing.double.expected", &[], self));
        }
        java_double(&n).ok_or_else(|| {
            self.cursor = start;
            CmdErr::at("parsing.double.invalid", &[s(&n)], self)
        })
    }
    pub fn read_float(&mut self) -> Result<f32, CmdErr> {
        let start = self.cursor;
        let n = self.number_slice();
        if n.is_empty() {
            return Err(CmdErr::at("parsing.float.expected", &[], self));
        }
        java_double(&n).map(|v| v as f32).ok_or_else(|| {
            self.cursor = start;
            CmdErr::at("parsing.float.invalid", &[s(&n)], self)
        })
    }
    pub fn read_unquoted(&mut self) -> String {
        let start = self.cursor;
        while self.can_read() && Self::unquoted_char(self.peek()) {
            self.skip();
        }
        self.read_slice(start)
    }
    pub fn read_quoted(&mut self) -> Result<String, CmdErr> {
        if !self.can_read() {
            return Ok(String::new());
        }
        let q = self.peek();
        if !Self::quote(q) {
            return Err(CmdErr::at("parsing.quote.expected.start", &[], self));
        }
        self.skip();
        self.read_until(q)
    }
    pub fn read_until(&mut self, term: char) -> Result<String, CmdErr> {
        let mut out = String::new();
        let mut esc = false;
        while self.can_read() {
            let c = self.read();
            if esc {
                if c == term || c == '\\' {
                    out.push(c);
                    esc = false;
                } else {
                    self.cursor -= 1;
                    return Err(CmdErr::at("parsing.quote.escape", &[s(c)], self));
                }
            } else if c == '\\' {
                esc = true;
            } else if c == term {
                return Ok(out);
            } else {
                out.push(c);
            }
        }
        Err(CmdErr::at("parsing.quote.expected.end", &[], self))
    }
    pub fn read_string(&mut self) -> Result<String, CmdErr> {
        if !self.can_read() {
            return Ok(String::new());
        }
        let c = self.peek();
        if Self::quote(c) {
            self.skip();
            return self.read_until(c);
        }
        Ok(self.read_unquoted())
    }
    pub fn read_bool(&mut self) -> Result<bool, CmdErr> {
        let start = self.cursor;
        let v = self.read_string()?;
        if v.is_empty() {
            return Err(CmdErr::at("parsing.bool.expected", &[], self));
        }
        match v.as_str() {
            "true" => Ok(true),
            "false" => Ok(false),
            _ => {
                self.cursor = start;
                Err(CmdErr::at("parsing.bool.invalid", &[s(&v)], self))
            }
        }
    }
    pub fn expect(&mut self, c: char) -> Result<(), CmdErr> {
        if !self.can_read() || self.peek() != c {
            return Err(CmdErr::at("parsing.expected", &[s(c)], self));
        }
        self.skip();
        Ok(())
    }
}

/// Java Double.parseDouble (명령에 오는 꼴: [-]숫자[.숫자] / .5 / 5. ) — "-" "." "1-2" 는 실패
pub fn java_double(n: &str) -> Option<f64> {
    let b = n.strip_prefix('-').unwrap_or(n);
    if b.is_empty() || b == "." || b.contains('-') || b.matches('.').count() > 1 {
        return None;
    }
    let t = if b.ends_with('.') { format!("{b}0") } else { b.to_string() };
    let t = if t.starts_with('.') { format!("0{t}") } else { t };
    let v: f64 = t.parse().ok()?;
    Some(if n.starts_with('-') { -v } else { v })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads() {
        let mut r = Reader::new("12 -3.5 \"a\\\"b\" word+.x true");
        assert_eq!(r.read_int().unwrap(), 12);
        r.skip();
        assert_eq!(r.read_double().unwrap(), -3.5);
        r.skip();
        assert_eq!(r.read_string().unwrap(), "a\"b");
        r.skip();
        assert_eq!(r.read_string().unwrap(), "word+.x");
        r.skip();
        assert!(r.read_bool().unwrap());
        let mut r = Reader::new("1.5");
        let e = r.read_int().unwrap_err();
        assert_eq!(e.key(), "parsing.int.invalid");
        assert_eq!(e.ctx.unwrap().1, 0);
        assert_eq!(java_double("5."), Some(5.0));
        assert_eq!(java_double(".5"), Some(0.5));
        assert_eq!(java_double("1-2"), None);
    }
}
