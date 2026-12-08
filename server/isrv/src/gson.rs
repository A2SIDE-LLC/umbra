//! 정품 채팅 성분 JSON (eu.a IChatComponent.Serializer + ez.a ChatStyle.Serializer) 과 그 밑의 Gson 2.2.4.
//!
//! - `parse_lenient` = `Gson.fromJson(String, …)` 이 쓰는 JsonReader (lenient = true) + 끝까지 읽었나 검사(assertFullConsumption).
//!   따옴표 없는 이름·값(`{text:"a",color:red}`), 작은따옴표, `=`/`=>`, `;` 구분, `#`·`//`·`/* */` 주석, `[1,]` → `[1,null]`.
//! - `Comp::from_json` = eu.a.deserialize, `Comp::to_json` = eu.a.serialize (Gson 기본 htmlSafe 이스케이프까지).
//! - `eu_parse` = `eu.a.a(String)`: 빈 글(공백뿐)은 `Ok(None)` (Gson 은 null).
//!
//! 대조: eu.java (eu.a), ez.java (ez.a), nr.java (enum 이름 소문자), et.a·ew.a (허용 동작).
//! 미확인: Gson 내부 오류 문구(우리 글은 비슷하게만), 숫자 리터럴은 원문 그대로 둔다(LazilyParsedNumber 와 같음).

use std::fmt::Write as _;

/// Gson JsonElement 와 같은 나무. 숫자는 원문(LazilyParsedNumber.toString 과 같다)
#[derive(Clone, Debug, PartialEq)]
pub enum J {
    Null,
    Bool(bool),
    Num(String),
    Str(String),
    Arr(Vec<J>),
    /// LinkedTreeMap: 같은 키를 다시 넣으면 자리는 처음 것, 값은 나중 것
    Obj(Vec<(String, J)>),
}

impl J {
    pub fn get(&self, k: &str) -> Option<&J> {
        match self {
            J::Obj(m) => m.iter().find(|(n, _)| n == k).map(|(_, v)| v),
            _ => None,
        }
    }
    fn is_primitive(&self) -> bool {
        matches!(self, J::Bool(_) | J::Num(_) | J::Str(_))
    }
    /// JsonElement.getAsString (JsonArray 는 원소 하나일 때만)
    pub fn as_string(&self) -> Result<String, String> {
        match self {
            J::Bool(b) => Ok(b.to_string()),
            J::Num(s) | J::Str(s) => Ok(s.clone()),
            J::Arr(a) if a.len() == 1 => a[0].as_string(),
            _ => Err(format!("{} 은 문자열로 읽을 수 없다", self.to_strict())),
        }
    }
    /// JsonPrimitive.getAsBoolean: 불이면 그대로, 아니면 Boolean.parseBoolean(getAsString())
    fn as_bool(&self) -> Result<bool, String> {
        match self {
            J::Bool(b) => Ok(*b),
            J::Arr(a) if a.len() == 1 => a[0].as_bool(),
            _ => Ok(self.as_string()?.eq_ignore_ascii_case("true")),
        }
    }
    /// 정식(strict) JSON 글 (Gson toJson 과 같은 이스케이프)
    pub fn to_strict(&self) -> String {
        let mut o = String::new();
        self.write(&mut o);
        o
    }
    fn write(&self, o: &mut String) {
        match self {
            J::Null => o.push_str("null"),
            J::Bool(b) => o.push_str(if *b { "true" } else { "false" }),
            J::Num(s) => o.push_str(s),
            J::Str(s) => quote(s, o),
            J::Arr(a) => {
                o.push('[');
                for (i, v) in a.iter().enumerate() {
                    if i > 0 {
                        o.push(',');
                    }
                    v.write(o);
                }
                o.push(']');
            }
            J::Obj(m) => {
                o.push('{');
                for (i, (k, v)) in m.iter().enumerate() {
                    if i > 0 {
                        o.push(',');
                    }
                    quote(k, o);
                    o.push(':');
                    v.write(o);
                }
                o.push('}');
            }
        }
    }
    /// serde 값으로 (숫자는 serde 가 못 읽으면 문자열로)
    pub fn to_serde(&self) -> serde_json::Value {
        use serde_json::Value;
        match self {
            J::Null => Value::Null,
            J::Bool(b) => Value::Bool(*b),
            J::Num(s) => serde_json::from_str::<serde_json::Number>(s).map(Value::Number).unwrap_or_else(|_| Value::String(s.clone())),
            J::Str(s) => Value::String(s.clone()),
            J::Arr(a) => Value::Array(a.iter().map(J::to_serde).collect()),
            J::Obj(m) => Value::Object(m.iter().map(|(k, v)| (k.clone(), v.to_serde())).collect()),
        }
    }
    pub fn from_serde(v: &serde_json::Value) -> J {
        use serde_json::Value;
        match v {
            Value::Null => J::Null,
            Value::Bool(b) => J::Bool(*b),
            Value::Number(n) => J::Num(n.to_string()),
            Value::String(s) => J::Str(s.clone()),
            Value::Array(a) => J::Arr(a.iter().map(J::from_serde).collect()),
            Value::Object(m) => J::Obj(m.iter().map(|(k, v)| (k.clone(), J::from_serde(v))).collect()),
        }
    }
}

/// Gson 이 서식 없는 글자 하나를 쓰는 꼴 (1.8 클라의 표지판 줄 = `"글자"`) — v1710 이 1.7 맨 글자를 1.8 로 옮길 때
pub fn quote_str(s: &str) -> String {
    let mut o = String::new();
    quote(s, &mut o);
    o
}

/// JsonWriter.string (htmlSafe): " \ 제어문자 · < > & = ' · U+2028/2029
fn quote(s: &str, o: &mut String) {
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\t' => o.push_str("\\t"),
            '\u{8}' => o.push_str("\\b"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\u{c}' => o.push_str("\\f"),
            '<' | '>' | '&' | '=' | '\'' | '\u{2028}' | '\u{2029}' => {
                let _ = write!(o, "\\u{:04x}", c as u32);
            }
            c if (c as u32) < 0x20 => {
                let _ = write!(o, "\\u{:04x}", c as u32);
            }
            c => o.push(c),
        }
    }
    o.push('"');
}

// ---------------------------------------------------------------------------
// JsonReader (lenient)
// ---------------------------------------------------------------------------

struct R<'a> {
    s: &'a [char],
    p: usize,
}

impl R<'_> {
    fn err<T>(&self, m: &str) -> Result<T, String> {
        Err(format!("{m} at column {}", self.p + 1))
    }
    /// nextNonWhitespace (lenient 주석 포함). None = 끝
    fn skip_ws(&mut self) -> Result<Option<char>, String> {
        while self.p < self.s.len() {
            let c = self.s[self.p];
            match c {
                ' ' | '\t' | '\n' | '\r' => self.p += 1,
                '#' => self.skip_line(),
                '/' if self.s.get(self.p + 1) == Some(&'*') => {
                    let start = self.p;
                    self.p += 2;
                    loop {
                        if self.p + 1 >= self.s.len() {
                            self.p = start;
                            return self.err("Unterminated comment");
                        }
                        if self.s[self.p] == '*' && self.s[self.p + 1] == '/' {
                            self.p += 2;
                            break;
                        }
                        self.p += 1;
                    }
                }
                '/' if self.s.get(self.p + 1) == Some(&'/') => self.skip_line(),
                _ => return Ok(Some(c)),
            }
        }
        Ok(None)
    }
    fn skip_line(&mut self) {
        while self.p < self.s.len() {
            let c = self.s[self.p];
            self.p += 1;
            if c == '\n' || c == '\r' {
                break;
            }
        }
    }
    /// isLiteral: 이 글자들에서 따옴표 없는 글이 끝난다
    fn is_literal(c: char) -> bool {
        !matches!(c, '/' | '\\' | ';' | '#' | '=' | '{' | '}' | '[' | ']' | ':' | ',' | ' ' | '\t' | '\u{c}' | '\r' | '\n')
    }
    fn quoted(&mut self, q: char) -> Result<String, String> {
        self.p += 1;
        let mut out = String::new();
        loop {
            let Some(&c) = self.s.get(self.p) else { return self.err("Unterminated string") };
            self.p += 1;
            if c == q {
                return Ok(out);
            }
            if c != '\\' {
                out.push(c);
                continue;
            }
            let Some(&e) = self.s.get(self.p) else { return self.err("Unterminated escape sequence") };
            self.p += 1;
            match e {
                'u' => {
                    if self.p + 4 > self.s.len() {
                        return self.err("Unterminated escape sequence");
                    }
                    let h: String = self.s[self.p..self.p + 4].iter().collect();
                    let Ok(n) = u32::from_str_radix(&h, 16) else { return self.err(&format!("\\u{h}")) };
                    self.p += 4;
                    out.push(char::from_u32(n).unwrap_or('\u{fffd}'));
                }
                't' => out.push('\t'),
                'b' => out.push('\u{8}'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                'f' => out.push('\u{c}'),
                // '\'' '"' '\\' 와 그 밖의 글자는 그대로 (2.2.4 readEscapeCharacter default)
                other => out.push(other),
            }
        }
    }
    fn literal(&mut self) -> String {
        let st = self.p;
        while self.p < self.s.len() && Self::is_literal(self.s[self.p]) {
            self.p += 1;
        }
        self.s[st..self.p].iter().collect()
    }
    /// peekNumber 가 받아들이는 JSON 숫자 모양인가
    fn is_number(t: &str) -> bool {
        let b = t.as_bytes();
        let mut i = 0;
        if b.get(i) == Some(&b'-') {
            i += 1;
        }
        let d0 = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        if i == d0 || (b[d0] == b'0' && i - d0 > 1) {
            return false;
        }
        if b.get(i) == Some(&b'.') {
            i += 1;
            let f0 = i;
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
            }
            if i == f0 {
                return false;
            }
        }
        if matches!(b.get(i), Some(b'e' | b'E')) {
            i += 1;
            if matches!(b.get(i), Some(b'+' | b'-')) {
                i += 1;
            }
            let e0 = i;
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
            }
            if i == e0 {
                return false;
            }
        }
        i == b.len()
    }
    fn value(&mut self, depth: u32) -> Result<J, String> {
        if depth > 512 {
            return self.err("too deep");
        }
        let Some(c) = self.skip_ws()? else { return self.err("End of input") };
        match c {
            '"' | '\'' => Ok(J::Str(self.quoted(c)?)),
            '{' => {
                self.p += 1;
                let mut m: Vec<(String, J)> = Vec::new();
                let mut first = true;
                loop {
                    let Some(c) = self.skip_ws()? else { return self.err("End of input") };
                    if c == '}' && first {
                        self.p += 1;
                        return Ok(J::Obj(m));
                    }
                    let name = match c {
                        '"' | '\'' => self.quoted(c)?,
                        c if Self::is_literal(c) => self.literal(),
                        _ => return self.err("Expected name"),
                    };
                    match self.skip_ws()? {
                        Some(':') => self.p += 1,
                        Some('=') => {
                            self.p += 1;
                            if self.s.get(self.p) == Some(&'>') {
                                self.p += 1;
                            }
                        }
                        _ => return self.err("Expected ':'"),
                    }
                    let v = self.value(depth + 1)?;
                    match m.iter_mut().find(|(k, _)| *k == name) {
                        Some(slot) => slot.1 = v,
                        None => m.push((name, v)),
                    }
                    first = false;
                    match self.skip_ws()? {
                        Some('}') => {
                            self.p += 1;
                            return Ok(J::Obj(m));
                        }
                        Some(',' | ';') => self.p += 1,
                        _ => return self.err("Unterminated object"),
                    }
                }
            }
            '[' => {
                self.p += 1;
                let mut a = Vec::new();
                if self.skip_ws()? == Some(']') {
                    self.p += 1;
                    return Ok(J::Arr(a));
                }
                loop {
                    // 값 자리의 , ; ] = null (lenient, "[1,]" → [1,null])
                    match self.skip_ws()? {
                        Some(',' | ';' | ']') => a.push(J::Null),
                        _ => a.push(self.value(depth + 1)?),
                    }
                    match self.skip_ws()? {
                        Some(']') => {
                            self.p += 1;
                            return Ok(J::Arr(a));
                        }
                        Some(',' | ';') => self.p += 1,
                        _ => return self.err("Unterminated array"),
                    }
                }
            }
            c if Self::is_literal(c) => {
                let t = self.literal();
                // peekKeyword: true/false/null (글자마다 대소문자 어느 쪽이든)
                if t.eq_ignore_ascii_case("true") {
                    Ok(J::Bool(true))
                } else if t.eq_ignore_ascii_case("false") {
                    Ok(J::Bool(false))
                } else if t.eq_ignore_ascii_case("null") {
                    Ok(J::Null)
                } else if Self::is_number(&t) {
                    Ok(J::Num(t))
                } else {
                    Ok(J::Str(t))
                }
            }
            _ => self.err("Expected value"),
        }
    }
}

/// Gson.fromJson(String) 과 같이: 빈 글이면 Ok(None), 값 뒤에 무언가 남으면 오류 ("JSON document was not fully consumed.")
pub fn parse_lenient(s: &str) -> Result<Option<J>, String> {
    let chars: Vec<char> = s.chars().collect();
    let mut r = R { s: &chars, p: 0 };
    // consumeNonExecutePrefix
    if chars.len() >= 5 && chars[..5] == [')', ']', '}', '\'', '\n'] {
        r.p = 5;
    }
    if r.skip_ws()?.is_none() {
        return Ok(None);
    }
    let v = r.value(0)?;
    if r.skip_ws()?.is_some() {
        return Err("JSON document was not fully consumed.".into());
    }
    Ok(Some(v))
}

// ---------------------------------------------------------------------------
// 채팅 성분 (eu / ez)
// ---------------------------------------------------------------------------

/// 정품 a (EnumChatFormatting) 이름 — nr: Enum.name() 소문자
pub const FORMATTING: [&str; 22] = [
    "black", "dark_blue", "dark_green", "dark_aqua", "dark_red", "dark_purple", "gold", "gray", "dark_gray", "blue", "green", "aqua", "red",
    "light_purple", "yellow", "white", "obfuscated", "bold", "strikethrough", "underline", "italic", "reset",
];
/// et.a 중 a() 가 참인 것 (open_file·twitch_user_info 는 버린다)
const CLICK: [&str; 4] = ["open_url", "run_command", "suggest_command", "change_page"];
const HOVER: [&str; 4] = ["show_text", "show_achievement", "show_item", "show_entity"];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Style {
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underlined: Option<bool>,
    pub strikethrough: Option<bool>,
    pub obfuscated: Option<bool>,
    pub color: Option<&'static str>,
    pub insertion: Option<String>,
    pub click: Option<(String, String)>,
    pub hover: Option<(String, Box<Comp>)>,
}

impl Style {
    /// ez.g() isEmpty
    pub fn is_empty(&self) -> bool {
        *self == Style::default()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Arg {
    Str(String),
    Comp(Comp),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Text(String),
    Translate(String, Vec<Arg>),
    Score { name: String, objective: String, value: String },
    Selector(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Comp {
    pub kind: Kind,
    pub style: Style,
    pub extra: Vec<Comp>,
}

/// ni.h (JsonUtils.getString): 문자열 원시값이어야 한다
fn json_string(o: &J, k: &str) -> Result<String, String> {
    match o.get(k) {
        Some(v @ (J::Str(_) | J::Num(_) | J::Bool(_))) => v.as_string(),
        Some(v) => Err(format!("Expected {k} to be a string, was {}", v.to_strict())),
        None => Err(format!("Missing {k}, expected to find a string")),
    }
}

impl Comp {
    pub fn text(s: impl Into<String>) -> Comp {
        Comp { kind: Kind::Text(s.into()), style: Style::default(), extra: Vec::new() }
    }

    /// eu.a.deserialize. JsonNull 을 바로 받으면 (배열·extra·with 원소) 오류, 빈 배열은 Ok(None)
    pub fn from_json(j: &J) -> Result<Option<Comp>, String> {
        if j.is_primitive() {
            return Ok(Some(Comp::text(j.as_string()?)));
        }
        match j {
            J::Arr(a) => {
                let mut root: Option<Comp> = None;
                for x in a {
                    let c = Self::from_json(x)?;
                    match (&mut root, c) {
                        (None, c) => root = c,
                        (Some(r), Some(c)) => r.extra.push(c),
                        // eu.a(null) 은 정품에선 NPE — 여기선 버린다 (미확인)
                        (Some(_), None) => {}
                    }
                }
                Ok(root)
            }
            J::Obj(_) => {
                let kind = if let Some(t) = j.get("text") {
                    Kind::Text(t.as_string()?)
                } else if let Some(t) = j.get("translate") {
                    let key = t.as_string()?;
                    let mut args = Vec::new();
                    if let Some(w) = j.get("with") {
                        let J::Arr(w) = w else { return Err("with 는 배열이어야 한다".into()) };
                        for x in w {
                            match Self::from_json(x)? {
                                Some(c) if matches!(c.kind, Kind::Text(_)) && c.style.is_empty() && c.extra.is_empty() => {
                                    let Kind::Text(s) = c.kind else { unreachable!() };
                                    args.push(Arg::Str(s));
                                }
                                Some(c) => args.push(Arg::Comp(c)),
                                None => args.push(Arg::Str("null".into())),
                            }
                        }
                    }
                    Kind::Translate(key, args)
                } else if let Some(sc) = j.get("score") {
                    if !matches!(sc, J::Obj(_)) {
                        return Err("score 는 객체여야 한다".into());
                    }
                    if sc.get("name").is_none() || sc.get("objective").is_none() {
                        return Err("A score component needs a least a name and an objective".into());
                    }
                    let value = if sc.get("value").is_some() { json_string(sc, "value")? } else { String::new() };
                    Kind::Score { name: json_string(sc, "name")?, objective: json_string(sc, "objective")?, value }
                } else if j.get("selector").is_some() {
                    Kind::Selector(json_string(j, "selector")?)
                } else {
                    return Err(format!("Don't know how to turn {} into a Component", j.to_strict()));
                };
                let mut extra = Vec::new();
                if let Some(e) = j.get("extra") {
                    let J::Arr(e) = e else { return Err("extra 는 배열이어야 한다".into()) };
                    if e.is_empty() {
                        return Err("Unexpected empty array of components".into());
                    }
                    for x in e {
                        if let Some(c) = Self::from_json(x)? {
                            extra.push(c);
                        }
                    }
                }
                Ok(Some(Comp { kind, style: Style::from_json(j)?, extra }))
            }
            _ => Err(format!("Don't know how to turn {} into a Component", j.to_strict())),
        }
    }

    /// eu.a.serialize (스타일 → extra → 본문 순서). 꾸밈·형제 없는 글은 문자열 하나
    pub fn to_j(&self) -> J {
        if let Kind::Text(t) = &self.kind {
            if self.style.is_empty() && self.extra.is_empty() {
                return J::Str(t.clone());
            }
        }
        let mut m = self.style.to_j();
        if !self.extra.is_empty() {
            m.push(("extra".into(), J::Arr(self.extra.iter().map(Comp::to_j).collect())));
        }
        match &self.kind {
            Kind::Text(t) => m.push(("text".into(), J::Str(t.clone()))),
            Kind::Translate(k, args) => {
                m.push(("translate".into(), J::Str(k.clone())));
                if !args.is_empty() {
                    let w = args
                        .iter()
                        .map(|a| match a {
                            Arg::Str(s) => J::Str(s.clone()),
                            Arg::Comp(c) => c.to_j(),
                        })
                        .collect();
                    m.push(("with".into(), J::Arr(w)));
                }
            }
            Kind::Score { name, objective, value } => {
                m.push((
                    "score".into(),
                    J::Obj(vec![("name".into(), J::Str(name.clone())), ("objective".into(), J::Str(objective.clone())), ("value".into(), J::Str(value.clone()))]),
                ));
            }
            Kind::Selector(s) => m.push(("selector".into(), J::Str(s.clone()))),
        }
        J::Obj(m)
    }

    pub fn to_json(&self) -> String {
        self.to_j().to_strict()
    }
}

impl Style {
    /// ez.a.deserialize (성분 객체 전체에서)
    fn from_json(o: &J) -> Result<Style, String> {
        let mut s = Style::default();
        let b = |k: &str| -> Result<Option<bool>, String> { o.get(k).map(J::as_bool).transpose() };
        s.bold = b("bold")?;
        s.italic = b("italic")?;
        s.underlined = b("underlined")?;
        s.strikethrough = b("strikethrough")?;
        s.obfuscated = b("obfuscated")?;
        if let Some(c) = o.get("color") {
            // nr: 이름표에 없거나 null 이면 null
            s.color = match c {
                J::Null => None,
                c => {
                    let n = c.as_string()?;
                    FORMATTING.iter().copied().find(|f| *f == n)
                }
            };
        }
        if let Some(i) = o.get("insertion") {
            s.insertion = Some(i.as_string()?);
        }
        if let Some(ce) = o.get("clickEvent") {
            if let J::Obj(_) = ce {
                let action = ce.get("action").filter(|a| a.is_primitive()).map(J::as_string).transpose()?;
                let value = ce.get("value").filter(|a| a.is_primitive()).map(J::as_string).transpose()?;
                if let (Some(a), Some(v)) = (action, value) {
                    if let Some(a) = CLICK.iter().find(|x| **x == a) {
                        s.click = Some((a.to_string(), v));
                    }
                }
            } else if !matches!(ce, J::Null) {
                return Err("clickEvent 는 객체여야 한다".into());
            }
        }
        if let Some(he) = o.get("hoverEvent") {
            if let J::Obj(_) = he {
                let action = he.get("action").filter(|a| a.is_primitive()).map(J::as_string).transpose()?;
                let value = match he.get("value") {
                    None | Some(J::Null) => None,
                    Some(v) => Comp::from_json(v)?,
                };
                if let (Some(a), Some(v)) = (action, value) {
                    if let Some(a) = HOVER.iter().find(|x| **x == a) {
                        s.hover = Some((a.to_string(), Box::new(v)));
                    }
                }
            } else if !matches!(he, J::Null) {
                return Err("hoverEvent 는 객체여야 한다".into());
            }
        }
        Ok(s)
    }

    /// ez.a.serialize 순서
    fn to_j(&self) -> Vec<(String, J)> {
        let mut m = Vec::new();
        for (k, v) in [("bold", self.bold), ("italic", self.italic), ("underlined", self.underlined), ("strikethrough", self.strikethrough), ("obfuscated", self.obfuscated)] {
            if let Some(v) = v {
                m.push((k.to_string(), J::Bool(v)));
            }
        }
        if let Some(c) = self.color {
            m.push(("color".into(), J::Str(c.into())));
        }
        if let Some(i) = &self.insertion {
            m.push(("insertion".into(), J::Str(i.clone())));
        }
        if let Some((a, v)) = &self.click {
            m.push(("clickEvent".into(), J::Obj(vec![("action".into(), J::Str(a.clone())), ("value".into(), J::Str(v.clone()))])));
        }
        if let Some((a, v)) = &self.hover {
            m.push(("hoverEvent".into(), J::Obj(vec![("action".into(), J::Str(a.clone())), ("value".into(), v.to_j())])));
        }
        m
    }
}

/// eu.a.a(String): Gson lenient 로 읽고 성분으로. 빈 글·null·빈 배열 = Ok(None)
pub fn eu_parse(s: &str) -> Result<Option<Comp>, String> {
    match parse_lenient(s)? {
        None | Some(J::Null) => Ok(None),
        Some(j) => Comp::from_json(&j),
    }
}

/// serde 값(정식 성분 모양) → Comp (tellraw 등 process_component 결과를 다시 정품 직렬화로)
pub fn comp_from_serde(v: &serde_json::Value) -> Result<Option<Comp>, String> {
    Comp::from_json(&J::from_serde(v))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> J {
        parse_lenient(s).unwrap().unwrap()
    }

    #[test]
    fn lenient_unquoted_names_and_values() {
        assert_eq!(p(r#"{text:"Made by",color:white,bold:true}"#).to_strict(), r#"{"text":"Made by","color":"white","bold":true}"#);
        assert_eq!(p("{a='x';b=>1}").to_strict(), r#"{"a":"x","b":1}"#);
        assert_eq!(p("[1,]").to_strict(), "[1,null]");
        assert_eq!(p("[,1]").to_strict(), "[null,1]");
        assert_eq!(p("TRUE").to_strict(), "true");
        assert_eq!(p("hello").to_strict(), r#""hello""#);
        assert_eq!(p("# c\n{/* x */a:1}").to_strict(), r#"{"a":1}"#);
        assert_eq!(p(r#"{a:1,a:2,b:3}"#).to_strict(), r#"{"a":2,"b":3}"#);
        assert!(parse_lenient("hello world").is_err(), "다 못 읽음");
        assert!(parse_lenient("{a:1,}").is_err(), "객체 끝 쉼표는 lenient 도 오류");
        assert_eq!(parse_lenient("  ").unwrap(), None);
    }

    #[test]
    fn grill_sign_line_becomes_vanilla_json() {
        let c = eu_parse(r#"{text:"Made by",color:white,bold:true}"#).unwrap().unwrap();
        assert_eq!(c.to_json(), r#"{"bold":true,"color":"white","text":"Made by"}"#);
        let c = eu_parse(r#"{text:"---",color:black,clickEvent:{action:"run_command",value:"fill ~ ~-4 ~-2 ~12 ~5 ~2 air"},bold:true}"#).unwrap().unwrap();
        assert_eq!(c.to_json(), r#"{"bold":true,"color":"black","clickEvent":{"action":"run_command","value":"fill ~ ~-4 ~-2 ~12 ~5 ~2 air"},"text":"---"}"#);
    }

    #[test]
    fn serializer_rules() {
        // 꾸밈 없는 글은 문자열, htmlSafe 이스케이프
        assert_eq!(eu_parse(r#"{"text":"a<b"}"#).unwrap().unwrap().to_json(), "\"a\\u003cb\"");
        // 모르는 색·허용 안 된 클릭은 버린다
        assert_eq!(eu_parse(r#"{text:x,color:pink,clickEvent:{action:open_file,value:"/"}}"#).unwrap().unwrap().to_json(), r#""x""#);
        // with 의 꾸밈 없는 글은 문자열로
        assert_eq!(eu_parse(r#"{translate:k,with:[{text:a},{text:b,bold:1}]}"#).unwrap().unwrap().to_json(), r#"{"translate":"k","with":["a",{"bold":false,"text":"b"}]}"#);
        assert!(eu_parse(r#"{color:red}"#).is_err());
        assert!(eu_parse(r#"{text:a,extra:[]}"#).is_err());
        assert_eq!(eu_parse("[]").unwrap(), None);
        assert_eq!(eu_parse(r#"["a",{text:b}]"#).unwrap().unwrap().to_json(), r#"{"extra":["b"],"text":"a"}"#);
    }
}
