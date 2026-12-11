// ---- modaisdk ---- SDK 소스(`mods-sdk/src`) → AI 용 요약표 (모듈별 공개 함수 시그니처 + 한 줄 설명).
//
// 손으로 쓴 목록이 아니라 **빌드 때 소스에서 뽑는다** — SDK 가 바뀌면 같이 바뀐다.
// 쓰는 곳 (둘 다 `include!` 로 이 파일을 끼운다):
//   - server/eklise-ai/build.rs    → Eklise AI 시스템 지시 (`modai_prompt.rs`, ---- ai4 ---- cosmo 에서 옮김 — cosmo 도 이 크레이트를 씀)
//   - 月蝕 런처(비공개) → MCP `read_guide topic=sdk` (Claude Code·Codex·opencode)
// 라이브러리 크레이트가 아니라 build.rs 용 조각이라 std 만 쓰고 의존성이 없다. 파서는 줄 단위 근사다:
// SDK 의 실제 모양(rustfmt 된 `pub fn` 한두 줄, `///` 설명)에 맞춘 것이고, 못 읽는 꼴은 빼고 넘어간다.
// 시험: server/eklise-ai `modai_prompt::tests` (주요 함수가 들어 있는지·크기 한도).

#[allow(dead_code)]
pub mod sdkdoc {
    use std::fmt::Write as _;
    use std::path::{Path, PathBuf};

    /// 설명 한 줄 최대 글자 수
    const DOC_MAX: usize = 40;

    /// 요약에서 빼는 파일 (호스트 import 선언·내부 런타임·JSON 도우미)
    /// `caps` 는 판정을 바꾸는 권한 기능, `input` 은 키·클릭을 대신 넣는 기능이라 AI 에게 보이지 않는다 (만들면 안 되는 것)
    /// ---- sdkdx ---- `compat` 은 판 표(모드 코드에서 안 부름), `settings`·`decl` 은 쓰는 꼴을 aiguide.md 가 코드로 보인다 — 뺀다 (크기 한도)
    const SKIP: &[&str] = &["sys.rs", "rt.rs", "json.rs", "caps.rs", "input.rs", "compat.rs", "settings.rs", "decl.rs"];

    /// 만들면 안 되는 함수 (입력 넣기) — 요약에서 뺀다. (모듈, 시작 글)
    const FORBID: &[(&str, &str)] = &[("ctl", "set_hold("), ("ctl", "enum Hold"), ("ctl", "action("), ("ctl", "enum Action")];

    /// 시그니처·설명 없이 함수 이름만 보여 줄 모듈 (덜 쓰는 것 — 크기를 줄이려고)
    const BRIEF: &[&str] = &["p4", "p4::wire", "pose", "board", "srvent", "content", "modapi", "res"];
    /// 시그니처는 두고 한 줄 설명만 빼는 모듈 (이름·인수로 뜻이 보이는 것 — 크기를 줄이려고)
    /// ---- postfix ---- `ev`(ExtendVERSION 도우미)는 쓰는 꼴·주요 메서드 뜻을 aiguide.md 「여러 버전 서버」 가 코드로 보인다 — 설명 뺌 (크기 한도)
    const NODOC: &[&str] = &["srvdata", "srvblock", "srvitem", "srv", "inv", "ents", "world", "cam", "board", "ent", "item", "block", "chat", "config", "ev"];
    /// 이름만 보여 줄 함수 묶음 (앞머리)
    const BRIEF_PREFIX: &[&str] = &["ease::"];

    struct Item {
        doc: String,
        text: String,
        is_fn: bool,
    }

    /// 이름만: 같은 주인(`Type.`·`mod::`·없음)이 이어지는 함수들을 한 줄로
    fn collapse(items: &[Item], brief: bool) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = Vec::new();
        let mut group: Option<(String, Vec<String>)> = None;
        let flush = |g: &mut Option<(String, Vec<String>)>, out: &mut Vec<(String, String)>| {
            if let Some((o, v)) = g.take() {
                let head = if o.is_empty() { "fn ".to_string() } else { o };
                out.push((format!("{head}{{{}}}", v.join(" ")), String::new()));
            }
        };
        for it in items {
            let short = it.is_fn && (brief || BRIEF_PREFIX.iter().any(|p| it.text.starts_with(p)));
            if !short {
                flush(&mut group, &mut out);
                // 설명 없는 상수가 이어지면 한 줄로
                if it.text.starts_with("const ") && (it.doc.is_empty() || brief) {
                    if let Some(last) = out.last_mut() {
                        if last.0.starts_with("const ") && last.1.is_empty() {
                            last.0.push_str(" · ");
                            last.0.push_str(&it.text["const ".len()..]);
                            continue;
                        }
                    }
                }
                // 이름만 모드면 상수·타입의 설명도 뺀다
                out.push((it.text.clone(), if brief { String::new() } else { it.doc.clone() }));
                continue;
            }
            let call = it.text.split('(').next().unwrap_or("");
            let call = call.split('<').next().unwrap_or(call);
            let cut = call.rfind(['.', ':']).map(|i| i + 1).unwrap_or(0);
            let (owner, name) = (call[..cut].to_string(), call[cut..].to_string());
            match &mut group {
                Some((o, v)) if *o == owner => v.push(name),
                _ => {
                    flush(&mut group, &mut out);
                    group = Some((owner, vec![name]));
                }
            }
        }
        flush(&mut group, &mut out);
        out
    }

    struct Module {
        name: String,
        about: String,
        import: Vec<String>,
        items: Vec<Item>,
    }

    /// SDK `src` 폴더 → 요약 글. 읽은 파일 목록도 돌려준다 (build.rs 의 rerun-if-changed 용)
    pub fn summary(src: &Path) -> (String, Vec<PathBuf>) {
        let mut files: Vec<PathBuf> = Vec::new();
        collect(src, &mut files);
        files.sort();
        let lib = std::fs::read_to_string(src.join("lib.rs")).unwrap_or_default();
        let mut mods = Vec::new();
        for f in &files {
            let rel = f.strip_prefix(src).unwrap().to_string_lossy().replace('\\', "/");
            let fname = rel.rsplit('/').next().unwrap_or("").to_string();
            if SKIP.contains(&fname.as_str()) {
                continue;
            }
            let name = if rel == "lib.rs" {
                "(루트) mc189_mod_sdk::".to_string()
            } else if rel == "types.rs" {
                "(루트 타입)".to_string()
            } else {
                rel.trim_end_matches(".rs").replace('/', "::")
            };
            // 비공개 모듈은 뺀다 (types 는 루트로 다시 내보내므로 둔다)
            let top = rel.split('/').next().unwrap().trim_end_matches(".rs");
            if rel != "lib.rs" && rel != "types.rs" && !lib.contains(&format!("pub mod {top};")) {
                continue;
            }
            let body = std::fs::read_to_string(f).unwrap_or_default();
            let mut m = parse(&name, &body, false);
            m.items.retain(|it| !FORBID.iter().any(|(md, pre)| *md == name && it.text.starts_with(pre)));
            // 입력 넣기 자리(`(v6 gameplay)` 표시: kind·sub INPUT, Mod::input)도 AI 에게 보이지 않는다
            m.items.retain(|it| !it.doc.starts_with("(v6 gameplay)"));
            if rel == "lib.rs" {
                m.items.retain(|it| !it.text.starts_with("const "));
            }
            mods.push(m);
        }
        let mut out = String::new();
        for m in &mods {
            if m.items.is_empty() {
                continue;
            }
            let _ = write!(out, "\n## {}", m.name);
            if !m.import.is_empty() {
                let _ = write!(out, " [{}]", m.import.join(","));
            }
            if !m.about.is_empty() {
                let _ = write!(out, " — {}", m.about);
            }
            out.push('\n');
            let nodoc = NODOC.contains(&m.name.as_str());
            for (text, doc) in collapse(&m.items, BRIEF.contains(&m.name.as_str())) {
                // 설명을 빼는 모듈이라도 타입(구조체 칸)·상수 묶음의 설명은 짧게 남긴다
                if doc.is_empty() || (nodoc && !text.starts_with("struct") && !text.starts_with("enum")) {
                    let _ = writeln!(out, "{text}");
                } else {
                    let _ = writeln!(out, "{text} — {doc}");
                }
            }
        }
        (out, files)
    }

    fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                collect(&p, out);
            } else if p.extension().and_then(|x| x.to_str()) == Some("rs") {
                out.push(p);
            }
        }
    }

    /// 한 줄 설명: 첫 문장, 링크 꺾쇠 걷기, 길면 자름
    fn short(doc: &str) -> String {
        short_n(doc, DOC_MAX)
    }

    fn short_n(doc: &str, max: usize) -> String {
        let mut s: String = doc.replace("[`", "`").replace("`]", "`");
        // [`x`](crate::y) 꼴의 뒤 괄호를 지운다
        while let Some(a) = s.find("`(crate::") {
            match s[a..].find(')') {
                Some(b) => s.replace_range(a + 1..a + b + 1, ""),
                None => break,
            }
        }
        for cut in [". ", "。", " — ", " (예", "\n"] {
            if let Some(i) = s.find(cut) {
                if i > 8 {
                    s.truncate(i);
                }
            }
        }
        let s = s.trim().trim_end_matches('.').trim();
        let n = s.chars().count();
        if n > max {
            let t: String = s.chars().take(max).collect();
            format!("{t}…")
        } else {
            s.to_string()
        }
    }

    /// 주석·글자 상수를 걷어 중괄호 세기용으로
    fn code_only(l: &str) -> String {
        let mut out = String::new();
        let b: Vec<char> = l.chars().collect();
        let mut i = 0;
        while i < b.len() {
            let c = b[i];
            if c == '/' && b.get(i + 1) == Some(&'/') {
                break;
            }
            if c == '"' {
                i += 1;
                while i < b.len() && b[i] != '"' {
                    if b[i] == '\\' {
                        i += 1;
                    }
                    i += 1;
                }
                out.push_str("\"\"");
                i += 1;
                continue;
            }
            if c == '\'' && i + 2 < b.len() && (b[i + 2] == '\'' || (b[i + 1] == '\\' && i + 3 < b.len() && b[i + 3] == '\'')) {
                i += if b[i + 1] == '\\' { 4 } else { 3 };
                out.push_str("' '");
                continue;
            }
            out.push(c);
            i += 1;
        }
        out
    }

    fn squash(s: &str) -> String {
        let mut o = String::new();
        let mut sp = false;
        for c in s.chars() {
            if c.is_whitespace() {
                sp = true;
            } else {
                if sp && !o.is_empty() && !matches!(c, ')' | ',' | ']' | '>') && !o.ends_with(['(', '[', '<']) {
                    o.push(' ');
                }
                sp = false;
                o.push(c);
            }
        }
        o.replace(",)", ")")
    }

    /// `fn` 시그니처를 짧게: `pub`·`const`·self 인수를 빼고, `impl Trait` 는 그대로
    fn fn_sig(raw: &str, owner: Option<&str>) -> String {
        let mut s = squash(raw);
        for p in ["pub const unsafe fn ", "pub const fn ", "pub unsafe fn ", "pub fn ", "fn "] {
            if let Some(r) = s.strip_prefix(p) {
                s = r.to_string();
                break;
            }
        }
        // 몸통 앞까지
        if let Some(i) = s.find(" where ") {
            s.truncate(i);
        }
        let s = s.trim_end_matches(['{', ';', ' ']).to_string();
        let mut is_method = false;
        let mut s2 = s.clone();
        for pat in ["(&mut self, ", "(&self, ", "(self, ", "(mut self, "] {
            if let Some(i) = s2.find(pat) {
                s2.replace_range(i..i + pat.len(), "(");
                is_method = true;
            }
        }
        for pat in ["(&mut self)", "(&self)", "(self)", "(mut self)"] {
            if let Some(i) = s2.find(pat) {
                s2.replace_range(i..i + pat.len(), "()");
                is_method = true;
            }
        }
        match owner {
            Some(o) if is_method => format!("{o}.{s2}"),
            Some(o) => format!("{o}::{s2}"),
            None => s2,
        }
    }

    fn emit_consts(m: &mut Module, n: &str, v: Vec<(String, String)>) {
        if v.is_empty() {
            return;
        }
        // 설명 있는 상수(사건 종류의 칸 순서 등)는 한 줄씩, 설명 없는 것은 이름만 한 줄로 모은다
        let names: Vec<String> = v.iter().filter(|x| x.1.is_empty()).map(|x| x.0.clone()).collect();
        if !names.is_empty() {
            m.items.push(Item { doc: String::new(), text: format!("{n}::{{{}}}", names.join(" ")), is_fn: false });
        }
        for (k, d) in v.into_iter().filter(|x| !x.1.is_empty()) {
            m.items.push(Item { doc: d, text: format!("{n}::{k}"), is_fn: false });
        }
    }

    fn parse(name: &str, body: &str, brief: bool) -> Module {
        let mut m = Module { name: name.to_string(), about: String::new(), import: Vec::new(), items: Vec::new() };
        let lines: Vec<&str> = body.lines().collect();
        // 머리 설명 (`//!` 첫 줄, 「---- 표시 ----」 는 걷는다)
        let head: Vec<&str> = lines.iter().take_while(|l| l.starts_with("//!")).map(|l| l.trim_start_matches("//!").trim()).collect();
        if let Some(h) = head.iter().find(|h| !h.is_empty()) {
            let mut h = h.to_string();
            while let (Some(a), true) = (h.find("----"), h.matches("----").count() >= 2) {
                let b = h[a + 4..].find("----").map(|x| a + 4 + x + 4).unwrap_or(a + 4);
                h.replace_range(a..b, "");
            }
            m.about = short(h.trim());
        }
        let mut depth: i32 = 0;
        let mut doc = String::new();
        let mut hidden = false;
        let mut skip_until: Option<i32> = None; // 이 깊이로 돌아올 때까지 건너뜀 (extern·test·비공개 블록)
        // (깊이, 이름, 종류) — impl/trait/mod 블록
        let mut ctx: Vec<(i32, String, &'static str)> = Vec::new();
        let mut consts: Vec<(i32, String, Vec<(String, String)>)> = Vec::new(); // 안쪽 pub mod 의 상수 모음
        let mut i = 0;
        while i < lines.len() {
            let raw = lines[i];
            let t = raw.trim();
            let code = code_only(raw);
            let opens = code.matches('{').count() as i32;
            let closes = code.matches('}').count() as i32;
            if let Some(d) = skip_until {
                depth += opens - closes;
                if depth <= d {
                    skip_until = None;
                }
                i += 1;
                continue;
            }
            if let Some(w) = t.strip_prefix("#[cfg_attr(target_arch = \"wasm32\", link(wasm_import_module = \"") {
                if let Some(n) = w.split('"').next() {
                    if !m.import.iter().any(|x| x == n) {
                        m.import.push(n.to_string());
                    }
                }
            }
            if t.starts_with("///") {
                let d = t.trim_start_matches('/').trim();
                if doc.is_empty() {
                    doc = d.to_string();
                } else if !d.is_empty() && !doc.contains('\n') && doc.chars().count() < 20 {
                    doc.push(' ');
                    doc.push_str(d);
                } else {
                    doc.push('\n');
                }
                i += 1;
                continue;
            }
            if t.starts_with("#[doc(hidden)]") {
                hidden = true;
                i += 1;
                continue;
            }
            if t.starts_with("#[cfg(test)]") {
                // 다음 항목 블록 전체를 건너뜀
                let mut j = i + 1;
                let mut dd = depth;
                let mut started = false;
                while j < lines.len() {
                    let c = code_only(lines[j]);
                    dd += c.matches('{').count() as i32 - c.matches('}').count() as i32;
                    if c.contains('{') {
                        started = true;
                    }
                    if (started && dd <= depth) || (!started && c.trim_end().ends_with(';')) {
                        break;
                    }
                    j += 1;
                }
                i = j + 1;
                doc.clear();
                continue;
            }
            if t.starts_with("#[") || t.is_empty() || t.starts_with("//") {
                if t.is_empty() {
                    doc.clear();
                }
                i += 1;
                continue;
            }
            // 지금 블록 문맥
            while let Some(&(d, _, _)) = ctx.last() {
                if depth <= d {
                    let (_, nm, kind) = ctx.pop().unwrap();
                    if kind == "mod" {
                        if let Some(pos) = consts.iter().position(|c| c.1 == nm) {
                            let (_, n, v) = consts.remove(pos);
                            emit_consts(&mut m, &n, v);
                        }
                    }
                } else {
                    break;
                }
            }
            let owner = ctx.last().filter(|c| c.2 == "impl" || c.2 == "trait").map(|c| c.1.clone());
            let in_mod = ctx.last().filter(|c| c.2 == "mod").map(|c| c.1.clone());
            let top = ctx.is_empty() || ctx.iter().all(|c| c.2 == "mod");
            let d = std::mem::take(&mut doc);
            let hid = std::mem::replace(&mut hidden, false);
            let docs = if brief { String::new() } else { short(&d) };

            if t.starts_with("extern \"C\"") || t.starts_with("unsafe extern") || t.starts_with("macro_rules!") {
                skip_until = Some(depth);
                depth += opens - closes;
                if depth <= skip_until.unwrap() {
                    skip_until = None;
                }
                i += 1;
                continue;
            }
            // 여러 줄 시그니처 모으기
            let gather = |i: &mut usize| -> String {
                let mut s = String::new();
                let mut k = *i;
                loop {
                    let c = code_only(lines[k]);
                    s.push_str(&c);
                    s.push(' ');
                    if c.contains('{') || c.trim_end().ends_with(';') || k + 1 >= lines.len() {
                        break;
                    }
                    k += 1;
                }
                // 건너뛴 줄의 중괄호도 세야 한다
                *i = k;
                s
            };
            let is_fn = t.starts_with("pub fn ") || t.starts_with("pub const fn ") || t.starts_with("pub unsafe fn ") || (owner.is_some() && ctx.last().unwrap().2 == "trait" && t.starts_with("fn "));
            if is_fn && !hid && (top || owner.is_some()) {
                let start = i;
                let s = gather(&mut i);
                let sig = s.split('{').next().unwrap_or(&s);
                let o = owner.as_deref().or(in_mod.as_deref());
                let text = match (&owner, &in_mod) {
                    (Some(_), _) => fn_sig(sig, o),
                    (None, Some(md)) => format!("{md}::{}", fn_sig(sig, None)),
                    _ => fn_sig(sig, None),
                };
                m.items.push(Item { doc: docs, text, is_fn: true });
                for k in start..=i {
                    let c = code_only(lines[k]);
                    depth += c.matches('{').count() as i32 - c.matches('}').count() as i32;
                }
                i += 1;
                continue;
            }
            if (t.starts_with("pub struct ") || t.starts_with("pub enum ")) && !hid && top {
                let is_enum = t.starts_with("pub enum ");
                let head = code_only(raw);
                let nm = head.split_whitespace().nth(2).unwrap_or("").split(['{', '(', '<', ';']).next().unwrap_or("").to_string();
                let generics = head.find('<').filter(|&a| head.find('{').map_or(true, |b| a < b)).map(|a| head[a..].split('{').next().unwrap_or("").trim().to_string()).unwrap_or_default();
                if head.contains('{') && !head.trim_end().ends_with('}') {
                    // 몸통 줄 모으기
                    let base = depth;
                    depth += opens - closes;
                    let mut fields = Vec::new();
                    i += 1;
                    let mut cur = String::new();
                    while i < lines.len() && depth > base {
                        let l = lines[i].trim();
                        let c = code_only(lines[i]);
                        let before = depth;
                        depth += c.matches('{').count() as i32 - c.matches('}').count() as i32;
                        if !(l.starts_with("//") || l.starts_with("#[")) && depth >= base {
                            let c = c.trim();
                            if is_enum {
                                // 변형: 첫 깊이(base+1)에서 시작해 쉼표로 끝나는 덩어리
                                if !c.is_empty() && c != "}" {
                                    cur.push_str(c);
                                    cur.push(' ');
                                }
                                if depth == base + 1 && (c.ends_with(',') || c.ends_with('}')) && before >= base + 1 {
                                    let v = squash(cur.trim().trim_end_matches(','));
                                    if !v.is_empty() && v != "}" {
                                        fields.push(v);
                                    }
                                    cur.clear();
                                }
                            } else if before == base + 1 && c.starts_with("pub ") {
                                fields.push(squash(c.trim_start_matches("pub ").trim_end_matches(',')));
                            }
                        }
                        i += 1;
                    }
                    if !cur.trim().is_empty() {
                        let v = squash(cur.trim().trim_end_matches(['}', ',', ' ']));
                        if !v.is_empty() {
                            fields.push(v);
                        }
                    }
                    let kw = if is_enum { "enum" } else { "struct" };
                    let body = if fields.is_empty() { String::from(" {..}") } else { format!(" {{ {} }}", fields.join(", ")) };
                    m.items.push(Item { doc: docs, text: format!("{kw} {nm}{generics}{body}"), is_fn: false });
                    continue;
                }
                // 한 줄 (튜플 구조체 등)
                let s = squash(head.trim().trim_start_matches("pub ").trim_end_matches(';'));
                m.items.push(Item { doc: docs, text: s, is_fn: false });
                depth += opens - closes;
                i += 1;
                continue;
            }
            if t.starts_with("pub const ") && !hid {
                let nm = t["pub const ".len()..].split([':', ' ']).next().unwrap_or("").to_string();
                if let Some(md) = &in_mod {
                    if let Some(c) = consts.iter_mut().find(|c| &c.1 == md) {
                        // 상수 설명은 칸 순서 같은 규칙이라 조금 길게 둔다
                        c.2.push((nm, if brief { String::new() } else { short_n(&d, 64) }));
                    }
                } else if owner.is_some() {
                    // impl 안 상수: Type::NAME
                    m.items.push(Item { doc: docs, text: format!("{}::{nm}", owner.as_deref().unwrap()), is_fn: false });
                } else if top {
                    let r = if raw.contains('"') { raw.split(" //").next().unwrap_or(raw).to_string() } else { code_only(raw) };
                    let s = squash(r.trim().trim_start_matches("pub const ").trim_end_matches(';'));
                    let s = if s.chars().count() > 70 { nm } else { s };
                    m.items.push(Item { doc: docs, text: format!("const {s}"), is_fn: false });
                }
                depth += opens - closes;
                i += 1;
                continue;
            }
            if t.starts_with("pub type ") && top && !hid {
                m.items.push(Item { doc: docs, text: squash(t.trim_start_matches("pub ").trim_end_matches(';')), is_fn: false });
                depth += opens - closes;
                i += 1;
                continue;
            }
            if t.starts_with("pub trait ") && top && !hid {
                let nm = t["pub trait ".len()..].split([':', ' ', '{', '<']).next().unwrap_or("").to_string();
                m.items.push(Item { doc: docs, text: format!("trait {nm}"), is_fn: false });
                ctx.push((depth, nm, "trait"));
                depth += opens - closes;
                i += 1;
                continue;
            }
            if (t.starts_with("impl") && (t.starts_with("impl ") || t.starts_with("impl<"))) && code.contains('{') {
                // impl Foo { / impl<T> Foo<T> { / impl Trait for Foo { (트레이트 구현은 건너뜀)
                let h = code.split('{').next().unwrap_or("");
                if h.contains(" for ") || hid {
                    skip_until = Some(depth);
                    depth += opens - closes;
                    i += 1;
                    continue;
                }
                let mut h = h.trim().trim_start_matches("impl").trim().to_string();
                if h.starts_with('<') {
                    if let Some(e) = h.find('>') {
                        h = h[e + 1..].trim().to_string();
                    }
                }
                let nm = h.split(['<', ' ']).next().unwrap_or("").to_string();
                let nm = match &in_mod {
                    Some(md) => format!("{md}::{nm}"),
                    None => nm,
                };
                ctx.push((depth, nm, "impl"));
                depth += opens - closes;
                i += 1;
                continue;
            }
            if t.starts_with("pub mod ") && code.contains('{') && !hid {
                let nm = t["pub mod ".len()..].split([' ', '{']).next().unwrap_or("").to_string();
                let full = match &in_mod {
                    Some(md) => format!("{md}::{nm}"),
                    None => nm,
                };
                if !docs.is_empty() {
                    m.items.push(Item { doc: docs, text: format!("mod {full}"), is_fn: false });
                }
                consts.push((depth, full.clone(), Vec::new()));
                ctx.push((depth, full, "mod"));
                depth += opens - closes;
                i += 1;
                continue;
            }
            // 그 밖: 비공개 블록(fn·impl·mod·struct) 은 몸통째 건너뜀
            if code.contains('{') && opens > closes {
                skip_until = Some(depth);
            }
            depth += opens - closes;
            i += 1;
        }
        // 파일 끝에서 닫히지 않은 mod 상수
        for (_, n, v) in std::mem::take(&mut consts) {
            emit_consts(&mut m, &n, v);
        }
        m
    }

    /// 예제 소스를 짧게: 머리 `//!` 첫 줄만 두고 주석 줄·빈 줄 겹침을 빼고, 그림·소리 파일을 끼우는
    /// `mc189_res!(… include_bytes! …)` 는 한 줄 안내로 바꾼다 (Eklise AI 는 .rs 만 보낼 수 있다)
    pub fn example_brief(src: &str) -> String {
        let mut out = String::new();
        let mut head = true;
        let mut in_res = false;
        let mut blank = false;
        for l in src.lines() {
            let t = l.trim();
            if t.starts_with("//!") {
                if head {
                    out.push_str(l);
                    out.push('\n');
                    head = false;
                }
                continue;
            }
            head = false;
            if in_res {
                if t.ends_with(");") {
                    in_res = false;
                }
                continue;
            }
            if t.contains("mc189_res!(") {
                out.push_str("// (그림·소리 파일 줄은 뺐다 — mc189_res!(\"a.png\" => include_bytes!(\"../assets/a.png\")))\n");
                in_res = !t.ends_with(");");
                continue;
            }
            if t.starts_with("//") {
                continue;
            }
            if t.is_empty() {
                if blank {
                    continue;
                }
                blank = true;
            } else {
                blank = false;
            }
            out.push_str(l);
            out.push('\n');
        }
        out
    }

    /// 문서(md)에서 제목에 `head` 가 든 절의 첫 표를 짧게: 칸 이름이 `` ` `` 로 시작하는 줄만, 한 줄 140자까지.
    /// 정의 JSON 칸(블록·아이템·조합법·몹) 처럼 SDK 소스에 없는 규칙을 AI 에게 줄 때 쓴다 (문서가 바뀌면 따라 바뀜)
    pub fn md_table(md: &str, head: &str) -> String {
        let mut out = String::new();
        let mut level = 0usize;
        let mut seen_table = false;
        for l in md.lines() {
            let h = l.chars().take_while(|c| *c == '#').count();
            if level == 0 {
                if h > 0 && l.contains(head) {
                    level = h;
                    out.push_str(l.trim_start_matches('#').trim());
                    out.push('\n');
                }
                continue;
            }
            if h > 0 && h <= level {
                break;
            }
            if l.starts_with('|') {
                seen_table = true;
                if !l.starts_with("| `") {
                    continue;
                }
                let cells: Vec<&str> = l.trim().trim_matches('|').split(" | ").map(|c| c.trim()).collect();
                let row = cells.join(" · ");
                let row: String = row.chars().take(140).collect();
                out.push_str("- ");
                out.push_str(&row);
                out.push('\n');
            } else if seen_table {
                break;
            }
        }
        out
    }

    /// 문서에서 제목에 `head` 가 든 절의 첫 ```json 울타리 (주석 포함 그대로)
    pub fn md_json(md: &str, head: &str) -> String {
        let mut on = false;
        let mut inside = false;
        let mut out = String::new();
        for l in md.lines() {
            if !on {
                on = l.starts_with('#') && l.contains(head);
                continue;
            }
            if !inside {
                if l.trim_start().starts_with("```json") {
                    inside = true;
                }
                continue;
            }
            if l.trim_start().starts_with("```") {
                break;
            }
            out.push_str(l);
            out.push('\n');
        }
        out
    }
}
