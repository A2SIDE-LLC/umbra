//! SNBT (명령 인자 dataTag) 읽기와 되쓰기 — 정품 ed(JsonToNBT) / dn.toString().
//! 명령의 `{CustomName:"이름",Health:5.0f}` 같은 인자를 dn(Compound) 으로 만든다.
//! 읽기는 ---- onecmd ---- 부터 정품 ed 를 그대로 옮긴 것 (예전 엄격한 파서는 따옴표 없는 빈칸 값을 거절해 1.8 원커맨드가 깨졌다).

use crate::nbt::{Compound, Tag};

/// ---- onecmd ---- 정품 ed.a(String) JsonToNBT 를 그대로 옮겼다 (느슨한 1.8 문법: 따옴표 없는 문자열 안 빈칸·`[1,2]` 정수 배열·
/// 목록 원소 종류가 첫 것과 다르면 버림·`{a:}` 는 빈 문자열 …). 오류 글도 정품 ec 메시지. 문자 단위는 Java char 대신 유니코드 문자 (미확인: 보조 평면 글자)
pub fn parse(text: &str) -> Result<Compound, String> {
    let s = jtrim(&text.chars().collect::<Vec<char>>());
    if s.first() != Some(&'{') {
        return Err("Invalid tag encountered, expected '{' as first char.".into());
    }
    if top_count(&s)? != 1 {
        return Err("Encountered multiple top tags, only one expected".into());
    }
    match node("tag", &s)?.build()? {
        Tag::Compound(c) => Ok(c),
        _ => Err("not a compound".into()),
    }
}

enum Node {
    Comp(String, Vec<Node>),
    List(String, Vec<Node>),
    Prim(String, Vec<char>),
}

fn st(v: &[char]) -> String {
    v.iter().collect()
}

/// String.trim(): 앞뒤의 ' ' 이하 문자
fn jtrim(v: &[char]) -> Vec<char> {
    let mut a = 0;
    let mut b = v.len();
    while a < b && v[a] <= ' ' {
        a += 1;
    }
    while b > a && v[b - 1] <= ' ' {
        b -= 1;
    }
    v[a..b].to_vec()
}

/// ed.b(String, int): 앞 글자가 \ 이고 그 \ 가 이스케이프되지 않았나
fn escaped(s: &[char], i: usize) -> bool {
    i > 0 && s[i - 1] == '\\' && !escaped(s, i - 1)
}

/// ed.b(String): 맨 위 괄호 묶음 수
fn top_count(s: &[char]) -> Result<i32, String> {
    let mut n = 0;
    let mut q = false;
    let mut stack: Vec<char> = Vec::new();
    for (i, &c) in s.iter().enumerate() {
        if c == '"' {
            if escaped(s, i) {
                if !q {
                    return Err(format!("Illegal use of \\\": {}", st(s)));
                }
            } else {
                q = !q;
            }
        } else if !q {
            if c != '{' && c != '[' {
                if c == '}' && stack.pop() != Some('{') {
                    return Err(format!("Unbalanced curly brackets {{}}: {}", st(s)));
                }
                if c == ']' && stack.pop() != Some('[') {
                    return Err(format!("Unbalanced square brackets []: {}", st(s)));
                }
            } else {
                if stack.is_empty() {
                    n += 1;
                }
                stack.push(c);
            }
        }
    }
    if q {
        return Err(format!("Unbalanced quotation: {}", st(s)));
    }
    if !stack.is_empty() {
        return Err(format!("Unbalanced brackets: {}", st(s)));
    }
    if n == 0 && !s.is_empty() {
        n = 1;
    }
    Ok(n)
}

/// `[-+\d|,\s]+` 를 [] 가 감싼 것 (정수 배열 모양 — 목록이 아니라 값으로 읽는다)
fn int_array_shape(s: &[char]) -> bool {
    s.len() >= 3 && s[0] == '[' && s[s.len() - 1] == ']' && s[1..s.len() - 1].iter().all(|&c| matches!(c, '-' | '+' | '|' | ',' | ' ' | '\t' | '\n' | '\u{b}' | '\u{c}' | '\r') || c.is_ascii_digit())
}

/// ed.a(String, String)
fn node(name: &str, v: &[char]) -> Result<Node, String> {
    let v = jtrim(v);
    if v.first() == Some(&'{') || (v.first() == Some(&'[') && !int_array_shape(&v)) {
        let comp = v[0] == '{';
        if v.len() < 2 {
            return Err(format!("String index out of range: {}", st(&v)));
        }
        let mut rest: Vec<char> = v[1..v.len() - 1].to_vec();
        let mut kids = Vec::new();
        while !rest.is_empty() {
            let x = split_item(&rest, comp)?;
            if !x.is_empty() {
                kids.push(item(&x, !comp)?);
            }
            if rest.len() < x.len() + 1 {
                break;
            }
            let c = rest[x.len()];
            if !matches!(c, ',' | '{' | '}' | '[' | ']') {
                return Err(format!("Unexpected token '{}' at: {}", c, st(&rest[x.len()..])));
            }
            rest = rest[x.len() + 1..].to_vec();
        }
        return Ok(if comp { Node::Comp(name.into(), kids) } else { Node::List(name.into(), kids) });
    }
    Ok(Node::Prim(name.into(), v))
}

/// ed.a(String, boolean): 이름·값으로 갈라 ed.a(이름, 값)
fn item(x: &[char], in_list: bool) -> Result<Node, String> {
    let n = item_name(x, in_list)?;
    let v = item_value(x, in_list)?;
    node(&st(&n), &v)
}

/// ed.b(String, boolean): 다음 원소 한 개의 글
fn split_item(s: &[char], comp: bool) -> Result<Vec<char>, String> {
    let mut colon = find_outside(s, ':');
    let comma = find_outside(s, ',');
    if comp {
        if colon < 0 {
            return Err(format!("Unable to locate name/value separator for string: {}", st(s)));
        }
        if comma != -1 && comma < colon {
            return Err(format!("Name error at: {}", st(s)));
        }
    } else if colon == -1 || colon > comma {
        colon = -1;
    }
    scan(s, colon)
}

/// ed.a(String, int)
fn scan(s: &[char], start: i32) -> Result<Vec<char>, String> {
    let mut stack: Vec<char> = Vec::new();
    let mut i = (start + 1) as usize;
    let mut q = false;
    let mut quoted = false;
    let mut seen = false;
    let mut qend: usize = 0;
    while i < s.len() {
        let c = s[i];
        if c == '"' {
            if escaped(s, i) {
                if !q {
                    return Err(format!("Illegal use of \\\": {}", st(s)));
                }
            } else {
                q = !q;
                if q && !seen {
                    quoted = true;
                }
                if !q {
                    qend = i;
                }
            }
        } else if !q {
            if c != '{' && c != '[' {
                if c == '}' && stack.pop() != Some('{') {
                    return Err(format!("Unbalanced curly brackets {{}}: {}", st(s)));
                }
                if c == ']' && stack.pop() != Some('[') {
                    return Err(format!("Unbalanced square brackets []: {}", st(s)));
                }
                if c == ',' && stack.is_empty() {
                    return Ok(s[..i].to_vec());
                }
            } else {
                stack.push(c);
            }
        }
        if !c.is_whitespace() {
            if !q && quoted && qend != i {
                return Ok(s[..qend + 1].to_vec());
            }
            seen = true;
        }
        i += 1;
    }
    Ok(s[..i.min(s.len())].to_vec())
}

/// ed.c(String, boolean)
fn item_name(x: &[char], in_list: bool) -> Result<Vec<char>, String> {
    let x = if in_list {
        let t = jtrim(x);
        if t.first() == Some(&'{') || t.first() == Some(&'[') {
            return Ok(Vec::new());
        }
        t
    } else {
        x.to_vec()
    };
    let c = find_outside(&x, ':');
    if c != -1 {
        Ok(jtrim(&x[..c as usize]))
    } else if in_list {
        Ok(Vec::new())
    } else {
        Err(format!("Unable to locate name/value separator for string: {}", st(&x)))
    }
}

/// ed.d(String, boolean)
fn item_value(x: &[char], in_list: bool) -> Result<Vec<char>, String> {
    let x = if in_list {
        let t = jtrim(x);
        if t.first() == Some(&'{') || t.first() == Some(&'[') {
            return Ok(t);
        }
        t
    } else {
        x.to_vec()
    };
    let c = find_outside(&x, ':');
    if c != -1 {
        Ok(jtrim(&x[c as usize + 1..]))
    } else if in_list {
        Ok(x)
    } else {
        Err(format!("Unable to locate name/value separator for string: {}", st(&x)))
    }
}

/// ed.a(String, char): 따옴표 밖 첫 ch (그 전에 { [ 가 나오면 -1)
fn find_outside(s: &[char], ch: char) -> i32 {
    let mut out = true;
    for (i, &c) in s.iter().enumerate() {
        if c == '"' {
            if !escaped(s, i) {
                out = !out;
            }
        } else if out {
            if c == ch {
                return i as i32;
            }
            if c == '{' || c == '[' {
                return -1;
            }
        }
    }
    -1
}

impl Node {
    fn name(&self) -> &str {
        match self {
            Node::Comp(n, _) | Node::List(n, _) | Node::Prim(n, _) => n,
        }
    }
    fn build(&self) -> Result<Tag, String> {
        match self {
            Node::Comp(_, kids) => {
                let mut c = Compound::new();
                for k in kids {
                    c.set(k.name(), k.build()?);
                }
                Ok(Tag::Compound(c))
            }
            Node::List(_, kids) => {
                // du.a(eb): 첫 원소가 종류를 정하고, 다른 종류는 버린다 (로그만)
                let mut kind = 0u8;
                let mut v = Vec::new();
                for k in kids {
                    let t = k.build()?;
                    let id = t.id();
                    if id == 0 {
                        continue;
                    }
                    if kind == 0 {
                        kind = id;
                    } else if kind != id {
                        continue;
                    }
                    v.push(t);
                }
                Ok(Tag::List(kind, v))
            }
            Node::Prim(_, v) => Ok(prim(v)),
        }
    }
}

/// `[-+]?[0-9]*\.?[0-9]+` 뒤에 접미사 하나 (suffix 가 None 이면 없음)
fn num_shape(s: &[char], suffix: Option<&[char]>, dot: bool) -> bool {
    let mut b: &[char] = s;
    if let Some(sx) = suffix {
        match b.last() {
            Some(c) if sx.contains(c) => b = &b[..b.len() - 1],
            _ => return false,
        }
    }
    if matches!(b.first(), Some('-') | Some('+')) {
        b = &b[1..];
    }
    if b.is_empty() {
        return false;
    }
    if !dot {
        return b.iter().all(|c| c.is_ascii_digit());
    }
    // [0-9]*\.?[0-9]+
    match b.iter().position(|&c| c == '.') {
        None => b.iter().all(|c| c.is_ascii_digit()),
        Some(p) => b[..p].iter().all(|c| c.is_ascii_digit()) && p + 1 < b.len() && b[p + 1..].iter().all(|c| c.is_ascii_digit()),
    }
}

/// ed.d.a(): 값 글 → 태그
fn prim(v: &[char]) -> Tag {
    let s = st(v);
    let body = |s: &str| s[..s.len() - s.chars().last().map_or(0, |c| c.len_utf8())].to_string();
    let unq = |s: &str| Tag::Str(s.replace("\\\"", "\""));
    if num_shape(v, Some(&['d', '|', 'D']), true) {
        return body(&s).parse::<f64>().map(Tag::Double).unwrap_or_else(|_| unq(&s));
    }
    if num_shape(v, Some(&['f', '|', 'F']), true) {
        return body(&s).parse::<f32>().map(Tag::Float).unwrap_or_else(|_| unq(&s));
    }
    if num_shape(v, Some(&['b', '|', 'B']), false) {
        return body(&s).parse::<i8>().map(Tag::Byte).unwrap_or_else(|_| unq(&s));
    }
    if num_shape(v, Some(&['l', '|', 'L']), false) {
        return body(&s).parse::<i64>().map(Tag::Long).unwrap_or_else(|_| unq(&s));
    }
    if num_shape(v, Some(&['s', '|', 'S']), false) {
        return body(&s).parse::<i16>().map(Tag::Short).unwrap_or_else(|_| unq(&s));
    }
    if num_shape(v, None, false) {
        return s.parse::<i32>().map(Tag::Int).unwrap_or_else(|_| unq(&s));
    }
    if num_shape(v, None, true) {
        return s.parse::<f64>().map(Tag::Double).unwrap_or_else(|_| unq(&s));
    }
    if s.eq_ignore_ascii_case("true") || s.eq_ignore_ascii_case("false") {
        return Tag::Byte(s.eq_ignore_ascii_case("true") as i8);
    }
    if s.starts_with('[') && s.ends_with(']') && s.len() >= 2 {
        // Splitter.on(',').omitEmptyStrings() → Integer.parseInt(trim)
        let inner = &s[1..s.len() - 1];
        let mut out = Vec::new();
        for part in inner.split(',').filter(|p| !p.is_empty()) {
            match part.trim().parse::<i32>() {
                Ok(n) => out.push(n),
                Err(_) => return Tag::Str(s.clone()),
            }
        }
        return Tag::Ints(out);
    }
    let mut b = s.clone();
    if b.len() >= 2 && b.starts_with('"') && b.ends_with('"') {
        b = b[1..b.len() - 1].to_string();
    }
    let b = b.replace("\\\"", "\"");
    let mut out = String::new();
    let cs: Vec<char> = b.chars().collect();
    let mut i = 0;
    while i < cs.len() {
        if i + 1 < cs.len() && cs[i] == '\\' && cs[i + 1] == '\\' {
            out.push('\\');
            i += 2;
        } else {
            out.push(cs[i]);
            i += 1;
        }
    }
    Tag::Str(out)
}

/// dn.toString(): 명령 메시지에 쓰는 짧은 표기. ---- onecmd ---- 정품 대조(tools/onecmd c entitydata)로 1.8 그대로:
/// 키 순서는 dn 의 HashMap 꺼내기 순서(cmd_tr::java_hash_order — 같은 칸은 넣은 순), 목록 du 는 "[0:a,1:b]",
/// 실수는 자바 Double/Float.toString ("20.0d", "1.0E-5d"), 바이트 배열 dl 은 "[n bytes]", 정수 배열 ds 는 "[1,2,]", 끝 dq 는 "END",
/// 문자열 ea 는 '"' 만 \" 로 (역빗금·줄바꿈은 그대로). 미확인: 자바 8 Double.toString 이 가장 짧은 자릿수보다 길게 내는 드문 값
pub fn write(c: &Compound) -> String {
    let mut ents: Vec<&(String, Tag)> = c.0.iter().collect();
    crate::cmd_tr::java_hash_order(&mut ents, |e| e.0.as_str());
    let mut out = String::from("{");
    for (i, (k, v)) in ents.into_iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(k);
        out.push(':');
        write_tag(&mut out, v);
    }
    out.push('}');
    out
}

/// java.lang.Double/Float.toString: 10^-3 ≤ |v| < 10^7 이면 소수 (정수도 ".0"), 아니면 "d.dddE±n"
pub fn java_float(v: f64, short: String, sci: String) -> String {
    if v.is_nan() {
        return "NaN".into();
    }
    if v.is_infinite() {
        return if v > 0.0 { "Infinity".into() } else { "-Infinity".into() };
    }
    let a = v.abs();
    if a == 0.0 || (1e-3..1e7).contains(&a) {
        if short.contains('.') { short } else { format!("{short}.0") }
    } else {
        let (m, e) = sci.split_once('e').unwrap_or((&sci, "0"));
        let m = if m.contains('.') { m.to_string() } else { format!("{m}.0") };
        format!("{m}E{e}")
    }
}

pub fn write_tag(out: &mut String, t: &Tag) {
    match t {
        Tag::End => out.push_str("END"),
        Tag::Byte(v) => {
            out.push_str(&v.to_string());
            out.push('b');
        }
        Tag::Short(v) => {
            out.push_str(&v.to_string());
            out.push('s');
        }
        Tag::Int(v) => out.push_str(&v.to_string()),
        Tag::Long(v) => {
            out.push_str(&v.to_string());
            out.push('L');
        }
        Tag::Float(v) => {
            out.push_str(&java_float(*v as f64, format!("{v:?}"), format!("{v:e}")));
            out.push('f');
        }
        Tag::Double(v) => {
            out.push_str(&java_float(*v, format!("{v:?}"), format!("{v:e}")));
            out.push('d');
        }
        Tag::Bytes(v) => {
            out.push_str(&format!("[{} bytes]", v.len()));
        }
        Tag::Str(s) => {
            out.push('"');
            out.push_str(&s.replace('"', "\\\""));
            out.push('"');
        }
        Tag::List(_, v) => {
            out.push('[');
            for (i, e) in v.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&i.to_string());
                out.push(':');
                write_tag(out, e);
            }
            out.push(']');
        }
        Tag::Compound(c) => out.push_str(&write(c)),
        Tag::Ints(v) => {
            out.push('[');
            for n in v {
                out.push_str(&n.to_string());
                out.push(',');
            }
            out.push(']');
        }
        // ---- isflat ---- 1.12 SNBT 에 long 배열 글꼴이 없다 — 1.13 꼴 [L;…]
        Tag::Longs(v) => {
            out.push_str("[L;");
            for (i, n) in v.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&n.to_string());
                out.push('L');
            }
            out.push(']');
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_vanilla_style_tags() {
        let c = parse(r#"{CustomName:"돼지",Health:5.0f,NoAI:1b,List:[1,2,3],L2:[a,b],Nested:{a:true},Cmd:/fill ~ ~-3 ~-1 ~ ~50 ~-1 stone}"#).unwrap();
        assert_eq!(c.str("CustomName"), "돼지");
        assert_eq!(c.get("Health"), Some(&Tag::Float(5.0)));
        assert_eq!(c.get("NoAI"), Some(&Tag::Byte(1)));
        // ed: `[1,2,3]` 은 정수 배열 모양이라 목록이 아니라 값 (ds)
        assert_eq!(c.get("List"), Some(&Tag::Ints(vec![1, 2, 3])));
        assert_eq!(c.list("L2").len(), 2);
        assert!(c.compound("Nested").unwrap().boolean("a"));
        // 따옴표 없는 값은 , } 까지 — 빈칸 그대로
        assert_eq!(c.str("Cmd"), "/fill ~ ~-3 ~-1 ~ ~50 ~-1 stone");
    }

    /// ed 의 느슨한 점들: 목록 종류가 다른 원소는 버림, 빈 값은 빈 문자열, 따옴표 안 \" 는 ", 바이트 범위 밖은 문자열
    #[test]
    fn vanilla_quirks() {
        let c = parse(r#"{a:[1,x,2b],b:,c:"q\"x",d:300b,e:1.5,f:[I;4,5]}"#).unwrap();
        assert_eq!(c.get("a"), Some(&Tag::List(3, vec![Tag::Int(1)])));
        assert_eq!(c.str("b"), "");
        assert_eq!(c.str("c"), "q\"x");
        assert_eq!(c.str("d"), "300b");
        assert_eq!(c.get("e"), Some(&Tag::Double(1.5)));
        assert_eq!(c.get("f"), Some(&Tag::List(8, vec![Tag::Str("I;4".into())])));
        let n = parse(r#"{Command:"summon FallingSand ~ ~1 ~ {Block:stone,Riding:{id:FallingSand}}",x:1}"#).unwrap();
        assert_eq!(n.str("Command"), "summon FallingSand ~ ~1 ~ {Block:stone,Riding:{id:FallingSand}}");
        assert_eq!(parse("{a:1} extra").unwrap_err(), "Unbalanced curly brackets {}: a:1} extr");
        assert_eq!(parse("a:1").unwrap_err(), "Invalid tag encountered, expected '{' as first char.");
    }

    #[test]
    fn writes_roundtrip() {
        let c = parse(r#"{id:"minecraft:stone",Count:3b,Damage:0s,tag:{display:{Name:"x y"}}}"#).unwrap();
        let s = write(&c);
        let d = parse(&s).unwrap();
        // dn 은 HashMap 이라 순서는 꺼내기 순서 — 같은 키·값인지만 본다
        assert_eq!(write(&d), s);
        for (k, v) in &c.0 {
            assert_eq!(d.get(k), Some(v), "{k}");
        }
        assert_eq!(s, r#"{id:"minecraft:stone",Count:3b,tag:{display:{Name:"x y"}},Damage:0s}"#);
    }

    #[test]
    fn rejects_garbage() {
        assert!(parse("{a:1} extra").is_err());
        assert!(parse("{a:1}{b:2}").is_err());
    }
}
