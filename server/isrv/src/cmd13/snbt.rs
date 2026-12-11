//! 1.13+ SNBT — 정품 1.16.5 TagParser(`mu`, 읽기)와 Tag.getPrettyDisplay(`mt.a(String,int)`, /data get 이 보이는 색 성분) ·
//! Tag.toString(`mt.toString`, 성분 없는 글). 1.8 ed(JsonToNBT, 느슨한 문법)와 달리 엄격하다: 따옴표 없는 글은 [A-Za-z0-9_+.-] 만,
//! 숫자 꼴은 정규식으로 가른다 (1b·2s·3L·4f·5d·6·7.0), `[B;…]`·`[I;…]`·`[L;…]` 배열.
//! 미확인: isrv nbt 에는 LongArray(12) 가 없어 `[L;…]` 은 Long 목록으로 둔다 (1.8 세계에는 없는 종류).

use super::reader::{s, CmdErr, Reader};
use crate::nbt::{Compound, Tag};
use serde_json::{json, Value};

fn type_name(t: &Tag) -> &'static str {
    // mt.b().b() getPrettyName — TagType 이름 (1.16.5 mv 등록 순)
    match t {
        Tag::Byte(_) => "TAG_Byte",
        Tag::Short(_) => "TAG_Short",
        Tag::Int(_) => "TAG_Int",
        Tag::Long(_) => "TAG_Long",
        Tag::Float(_) => "TAG_Float",
        Tag::Double(_) => "TAG_Double",
        Tag::Bytes(_) => "TAG_Byte_Array",
        Tag::Str(_) => "TAG_String",
        Tag::List(..) => "TAG_List",
        Tag::Compound(_) => "TAG_Compound",
        Tag::Ints(_) => "TAG_Int_Array",
        #[allow(unreachable_patterns)]
        _ => "TAG_End",
    }
}

fn type_name_id(id: u8) -> &'static str {
    ["TAG_End", "TAG_Byte", "TAG_Short", "TAG_Int", "TAG_Long", "TAG_Float", "TAG_Double", "TAG_Byte_Array", "TAG_String", "TAG_List", "TAG_Compound", "TAG_Int_Array", "TAG_Long_Array"]
        .get(id as usize)
        .copied()
        .unwrap_or("UNKNOWN")
}

fn has_sep(r: &mut Reader) -> bool {
    r.skip_ws();
    if r.can_read() && r.peek() == ',' {
        r.skip();
        r.skip_ws();
        return true;
    }
    false
}

/// mu.f() readStruct
pub fn read_struct(r: &mut Reader) -> Result<Compound, CmdErr> {
    r.expect('{')?;
    let mut c = Compound::new();
    r.skip_ws();
    while r.can_read() && r.peek() != '}' {
        let start = r.cursor;
        let key = read_key(r)?;
        if key.is_empty() {
            r.cursor = start;
            return Err(CmdErr::at("argument.nbt.expected.key", &[], r));
        }
        r.expect(':')?;
        let v = read_value(r)?;
        c.set(&key, v);
        if !has_sep(r) {
            break;
        }
        if !r.can_read() {
            return Err(CmdErr::at("argument.nbt.expected.key", &[], r));
        }
    }
    r.expect('}')?;
    Ok(c)
}

fn read_key(r: &mut Reader) -> Result<String, CmdErr> {
    r.skip_ws();
    if !r.can_read() {
        return Err(CmdErr::at("argument.nbt.expected.key", &[], r));
    }
    r.read_string()
}

/// mu.d() readValue
pub fn read_value(r: &mut Reader) -> Result<Tag, CmdErr> {
    r.skip_ws();
    if !r.can_read() {
        return Err(CmdErr::at("argument.nbt.expected.value", &[], r));
    }
    match r.peek() {
        '{' => Ok(Tag::Compound(read_struct(r)?)),
        '[' => read_list(r),
        _ => read_typed(r),
    }
}

fn read_typed(r: &mut Reader) -> Result<Tag, CmdErr> {
    r.skip_ws();
    let start = r.cursor;
    if Reader::quote(r.peek()) {
        return Ok(Tag::Str(r.read_quoted()?));
    }
    let v = r.read_unquoted();
    if v.is_empty() {
        r.cursor = start;
        return Err(CmdErr::at("argument.nbt.expected.value", &[], r));
    }
    Ok(typed(&v))
}

fn digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

/// [-+]?(?:0|[1-9][0-9]*)
fn int_pat(s: &str) -> bool {
    let b = s.strip_prefix(['-', '+']).unwrap_or(s);
    b == "0" || (digits(b) && !b.starts_with('0'))
}

/// [-+]?(?:[0-9]+[.]?|[0-9]*[.][0-9]+)(?:e[-+]?[0-9]+)?  (대소문자 무시) — `dot_needed` 면 [0-9]+[.] 꼴(점 필수)
fn float_pat(s: &str, dot_needed: bool) -> bool {
    let b = s.strip_prefix(['-', '+']).unwrap_or(s);
    let (mant, exp) = match b.find(['e', 'E']) {
        Some(i) => (&b[..i], Some(&b[i + 1..])),
        None => (b, None),
    };
    if let Some(e) = exp {
        let e = e.strip_prefix(['-', '+']).unwrap_or(e);
        if !digits(e) {
            return false;
        }
    }
    let ok = match mant.split_once('.') {
        None => !dot_needed && digits(mant),
        Some((a, "")) => digits(a),
        Some((a, f)) => (a.is_empty() || digits(a)) && digits(f),
    };
    ok
}

fn java_f64(s: &str) -> Option<f64> {
    let t = s.strip_prefix('+').unwrap_or(s);
    let t = if t.ends_with('.') { format!("{t}0") } else { t.to_string() };
    let t = t.replace(".e", ".0e").replace(".E", ".0E");
    t.parse::<f64>().ok()
}

/// mu.c(String) type — 정규식으로 가르고 숫자 범위 밖(NumberFormatException)이면 글
pub fn typed(v: &str) -> Tag {
    let (body, last) = v.split_at(v.len() - v.chars().last().map_or(0, |c| c.len_utf8()));
    let low = last.to_ascii_lowercase();
    let r = (|| -> Option<Tag> {
        if low == "f" && float_pat(body, false) {
            return Some(Tag::Float(java_f64(body)? as f32));
        }
        if low == "b" && int_pat(body) {
            return body.trim_start_matches('+').parse::<i8>().ok().map(Tag::Byte);
        }
        if low == "l" && int_pat(body) {
            return body.trim_start_matches('+').parse::<i64>().ok().map(Tag::Long);
        }
        if low == "s" && int_pat(body) {
            return body.trim_start_matches('+').parse::<i16>().ok().map(Tag::Short);
        }
        if int_pat(v) {
            return v.trim_start_matches('+').parse::<i32>().ok().map(Tag::Int);
        }
        if low == "d" && float_pat(body, false) {
            return Some(Tag::Double(java_f64(body)?));
        }
        if float_pat(v, true) {
            return Some(Tag::Double(java_f64(v)?));
        }
        if v.eq_ignore_ascii_case("true") {
            return Some(Tag::Byte(1));
        }
        if v.eq_ignore_ascii_case("false") {
            return Some(Tag::Byte(0));
        }
        None
    })();
    r.unwrap_or_else(|| Tag::Str(v.to_string()))
}

fn read_list(r: &mut Reader) -> Result<Tag, CmdErr> {
    if r.can_read_n(3) && !Reader::quote(r.peek_at(1)) && r.peek_at(2) == ';' {
        return read_array(r);
    }
    r.expect('[')?;
    r.skip_ws();
    if !r.can_read() {
        return Err(CmdErr::at("argument.nbt.expected.value", &[], r));
    }
    let mut items = Vec::new();
    let mut ty: i32 = -1;
    while r.peek() != ']' {
        let start = r.cursor;
        let t = read_value(r)?;
        let id = t.id() as i32;
        if ty < 0 {
            ty = id;
        } else if id != ty {
            r.cursor = start;
            return Err(CmdErr::at("argument.nbt.list.mixed", &[s(type_name(&t)), s(type_name_id(ty as u8))], r));
        }
        items.push(t);
        if !has_sep(r) {
            break;
        }
        if !r.can_read() {
            return Err(CmdErr::at("argument.nbt.expected.value", &[], r));
        }
    }
    r.expect(']')?;
    Ok(Tag::List(if ty < 0 { 0 } else { ty as u8 }, items))
}

fn read_array(r: &mut Reader) -> Result<Tag, CmdErr> {
    r.expect('[')?;
    let start = r.cursor;
    let c = r.read();
    r.read();
    r.skip_ws();
    if !r.can_read() {
        return Err(CmdErr::at("argument.nbt.expected.value", &[], r));
    }
    let (want, arr_name) = match c {
        'B' => (1u8, "TAG_Byte_Array"),
        'L' => (4, "TAG_Long_Array"),
        'I' => (3, "TAG_Int_Array"),
        _ => {
            r.cursor = start;
            return Err(CmdErr::at("argument.nbt.array.invalid", &[s(c)], r));
        }
    };
    let mut vals: Vec<Tag> = Vec::new();
    while r.peek() != ']' {
        let start = r.cursor;
        let t = read_value(r)?;
        if t.id() != want {
            r.cursor = start;
            return Err(CmdErr::at("argument.nbt.array.mixed", &[s(type_name(&t)), s(arr_name)], r));
        }
        vals.push(t);
        if !has_sep(r) {
            break;
        }
        if !r.can_read() {
            return Err(CmdErr::at("argument.nbt.expected.value", &[], r));
        }
    }
    r.expect(']')?;
    Ok(match c {
        'B' => Tag::Bytes(vals.iter().map(|t| if let Tag::Byte(b) = t { *b as u8 } else { 0 }).collect()),
        'I' => Tag::Ints(vals.iter().map(|t| if let Tag::Int(b) = t { *b } else { 0 }).collect()),
        // 미확인: LongArray 칸이 없다 — Long 목록
        _ => Tag::List(4, vals),
    })
}

/// mu.a(String) parseTag: 글 전체가 compound 하나여야 (뒤에 남으면 argument.nbt.trailing)
pub fn parse_full(text: &str) -> Result<Compound, CmdErr> {
    let mut r = Reader::new(text);
    let c = read_struct(&mut r)?;
    r.skip_ws();
    if r.can_read() {
        return Err(CmdErr::at("argument.nbt.trailing", &[], &r));
    }
    Ok(c)
}

// ───────── 쓰기 ─────────

/// ms.b(String) quoteAndEscape
pub fn quote(v: &str) -> String {
    let mut q: char = '\0';
    let mut b = String::from(" ");
    for c in v.chars() {
        if c == '\\' {
            b.push('\\');
        } else if c == '"' || c == '\'' {
            if q == '\0' {
                q = if c == '"' { '\'' } else { '"' };
            }
            if q == c {
                b.push('\\');
            }
        }
        b.push(c);
    }
    if q == '\0' {
        q = '"';
    }
    b.replace_range(0..1, &q.to_string());
    b.push(q);
    b
}

fn simple_key(k: &str) -> bool {
    !k.is_empty() && k.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '+' | '-'))
}

/// 정품 CompoundTag 은 HashMap — 열쇠 순서는 Java HashMap 순회 순서
pub fn keys_in_order(c: &Compound) -> Vec<String> {
    let mut k: Vec<String> = c.0.iter().map(|(k, _)| k.clone()).collect();
    crate::tags::hashset_order(&mut k);
    k
}

fn num(text: String, suffix: Option<&str>) -> Value {
    match suffix {
        Some(sfx) => json!({ "text": text, "color": "gold", "extra": [{ "text": sfx, "color": "red" }] }),
        None => json!({ "text": text, "color": "gold" }),
    }
}

fn text(t: &str) -> Value {
    json!({ "text": t })
}

/// mt.l() getPrettyDisplay (들여쓰기 "" 깊이 0) — /data get 의 색 성분
pub fn pretty(t: &Tag) -> Value {
    use crate::cmd::{jfloat, jnum};
    match t {
        Tag::Byte(v) => num(v.to_string(), Some("b")),
        Tag::Short(v) => num(v.to_string(), Some("s")),
        Tag::Int(v) => num(v.to_string(), None),
        Tag::Long(v) => num(v.to_string(), Some("L")),
        Tag::Float(v) => num(jfloat(*v), Some("f")),
        Tag::Double(v) => num(jnum(*v), Some("d")),
        Tag::Str(v) => {
            let q = quote(v);
            let qc = &q[..1];
            json!({ "text": qc, "extra": [{ "text": &q[1..q.len() - 1], "color": "green" }, text(qc)] })
        }
        Tag::Bytes(b) => arr("B", b.iter().map(|x| (*x as i8).to_string()).collect(), true),
        Tag::Ints(b) => arr("I", b.iter().map(|x| x.to_string()).collect(), false),
        Tag::List(id, items) => {
            if items.is_empty() {
                return text("[]");
            }
            // 숫자 종류(1..6)이고 8개 이하면 한 줄 ", "
            let mut extra = Vec::new();
            for (i, it) in items.iter().enumerate() {
                if (1..=6).contains(id) && items.len() <= 8 {
                    if i != 0 {
                        extra.push(text(", "));
                    }
                    extra.push(pretty(it));
                } else {
                    let mut e = vec![pretty(it)];
                    if i != items.len() - 1 {
                        e.push(text(","));
                        e.push(text(" "));
                    }
                    extra.push(json!({ "text": "", "extra": e }));
                }
            }
            extra.push(text("]"));
            json!({ "text": "[", "extra": extra })
        }
        Tag::Compound(c) => {
            if c.0.is_empty() {
                return text("{}");
            }
            let keys = keys_in_order(c);
            let mut extra = Vec::new();
            for (i, k) in keys.iter().enumerate() {
                let kc = if simple_key(k) {
                    json!({ "text": k, "color": "aqua" })
                } else {
                    let q = quote(k);
                    let qc = &q[..1];
                    json!({ "text": qc, "extra": [{ "text": &q[1..q.len() - 1], "color": "aqua" }, text(qc)] })
                };
                let mut e = vec![kc, text(":"), text(" "), pretty(c.get(k).unwrap())];
                if i != keys.len() - 1 {
                    e.push(text(","));
                    e.push(text(" "));
                }
                extra.push(json!({ "text": "", "extra": e }));
            }
            extra.push(text("}"));
            json!({ "text": "{", "extra": extra })
        }
        #[allow(unreachable_patterns)]
        _ => text(""),
    }
}

/// ma·mh·mk: "[" + 빨강 글자 + ";" + (" " 금색 숫자 [+ 빨강 접미]) + "," … + "]" (바이트·롱은 숫자마다 접미)
fn arr(letter: &str, vals: Vec<String>, suffix: bool) -> Value {
    let mut extra = vec![json!({ "text": letter, "color": "red" }), text(";")];
    let n = vals.len();
    for (i, v) in vals.into_iter().enumerate() {
        extra.push(text(" "));
        if suffix {
            extra.push(json!({ "text": v, "color": "gold" }));
            extra.push(json!({ "text": letter, "color": "red" }));
        } else {
            extra.push(json!({ "text": v, "color": "gold" }));
        }
        if i != n - 1 {
            extra.push(text(","));
        }
    }
    extra.push(text("]"));
    json!({ "text": "[", "extra": extra })
}

/// mt.toString() (1.16.5: 열쇠는 단순하면 그대로, 아니면 따옴표 · 숫자 접미 · 글은 quote)
pub fn to_string(t: &Tag) -> String {
    use crate::cmd::{jfloat, jnum};
    match t {
        Tag::Byte(v) => format!("{v}b"),
        Tag::Short(v) => format!("{v}s"),
        Tag::Int(v) => v.to_string(),
        Tag::Long(v) => format!("{v}L"),
        Tag::Float(v) => format!("{}f", jfloat(*v)),
        Tag::Double(v) => format!("{}d", jnum(*v)),
        Tag::Str(v) => quote(v),
        Tag::Bytes(b) => format!("[B;{}]", b.iter().map(|x| format!("{}B", *x as i8)).collect::<Vec<_>>().join(",")),
        Tag::Ints(b) => format!("[I;{}]", b.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(",")),
        Tag::List(_, items) => format!("[{}]", items.iter().map(to_string).collect::<Vec<_>>().join(",")),
        Tag::Compound(c) => {
            let keys = keys_in_order(c);
            let parts: Vec<String> = keys.iter().map(|k| format!("{}:{}", if simple_key(k) { k.clone() } else { quote(k) }, to_string(c.get(k).unwrap()))).collect();
            format!("{{{}}}", parts.join(","))
        }
        #[allow(unreachable_patterns)]
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn typed_values() {
        assert!(matches!(typed("1b"), Tag::Byte(1)));
        assert!(matches!(typed("300b"), Tag::Str(_)), "범위 밖은 글");
        assert!(matches!(typed("-2s"), Tag::Short(-2)));
        assert!(matches!(typed("5"), Tag::Int(5)));
        assert!(matches!(typed("05"), Tag::Str(_)));
        assert!(matches!(typed("5L"), Tag::Long(5)));
        assert!(matches!(typed("1.5f"), Tag::Float(f) if f == 1.5));
        assert!(matches!(typed("2.0"), Tag::Double(d) if d == 2.0));
        assert!(matches!(typed("2."), Tag::Double(d) if d == 2.0));
        assert!(matches!(typed("3d"), Tag::Double(d) if d == 3.0));
        assert!(matches!(typed("true"), Tag::Byte(1)));
        assert!(matches!(typed("abc"), Tag::Str(_)));
    }
    #[test]
    fn struct_and_errors() {
        let c = parse_full("{a:1b,\"b c\":'x',l:[1,2],i:[I;1,2],n:{}}").unwrap();
        assert!(matches!(c.get("a"), Some(Tag::Byte(1))));
        assert!(matches!(c.get("b c"), Some(Tag::Str(v)) if v == "x"));
        assert!(matches!(c.get("i"), Some(Tag::Ints(v)) if v == &[1, 2]));
        let e = parse_full("{l:[1,2b]}").unwrap_err();
        assert_eq!(e.key(), "argument.nbt.list.mixed");
        assert_eq!(parse_full("{a:1}x").unwrap_err().key(), "argument.nbt.trailing");
        assert_eq!(parse_full("{:1}").unwrap_err().key(), "argument.nbt.expected.key");
        assert_eq!(parse_full("{a:}").unwrap_err().key(), "argument.nbt.expected.value");
        assert_eq!(quote("it's"), "\"it's\"");
        assert_eq!(quote("a\"b"), "'a\"b'");
        assert_eq!(to_string(&Tag::Compound(parse_full("{a:1b}").unwrap())), "{a:1b}");
    }
}
