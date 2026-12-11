//! ---- sdkdx ---- 콘텐츠를 **한 번만** 선언한다: 블록·아이템·몹을 표 하나에 적으면 등록(클라·서버 `common`)과
//! 모양(클라 `client`)이 같이 되고, 훅에서 쓸 번호도 그 표에서 컴파일 때 나온다.
//!
//! 예전 방식(`reg::block_def` + `block::model` 을 따로 부르고, 훅에서 `h.blk == 1` 처럼 순번을 손으로 맞춤)과 같은 import·같은 바이트를
//! 쓰므로 같이 써도 되고, 같은 순서로 적으면 등록 해시도 같다.
//!
//! ```ignore
//! use mc189_mod_sdk::decl::{Block, Content, Item, Mob};
//! pub const CONTENT: Content = Content::new()
//!     .blocks(&[
//!         Block::new("moon_lamp", r#"{"light":15,"sound":"glass"}"#).cube("lamp.png"),
//!         Block::new("ledge", LEDGE_DEF).per_meta(&["ledge_0.json", "ledge_1.json"], "ledge.png"),
//!     ])
//!     .items(&[Item::new("moon_shard", r#"{"display":"달 조각"}"#).texture("moon_shard.png")])
//!     .mobs(&[Mob::new("puff", PUFF_DEF).model("puff.bbmodel", "puff.png").clips("puff.animation.json", "idle", "walk")])
//!     .recipes(&[r#"{"type":"smelting","input":"minecraft:glowstone_dust","result":"my_mod:moon_shard","xp":0.7}"#]);
//! mc189_mod_sdk::mc189_content!(CONTENT);      // 이름 겹침·글자·정의 JSON 의 name 을 컴파일 때 검사
//! const LAMP: u32 = CONTENT.block("moon_lamp"); // 표에 없는 이름이면 컴파일이 멈춘다
//!
//! fn common() { CONTENT.common(); }   // 양쪽 (mc189_mod_v5! 의 common = common)
//! fn client() { CONTENT.client(); }   // 클라만 (client = client)
//! fn on_block(h: &srvblock::Hook) -> i32 { if h.blk == LAMP { /* … */ } 0 }
//! ```
//! - 정의 JSON 에는 `"name"` 을 안 적어도 된다 (적으면 표의 이름과 같아야 한다 — 컴파일 때 본다). 빈 글 `""` = 기본 정의.
//! - 등록 순서: 블록 → 아이템 → 몹 → 조합법 → 크리에이티브 탭. 훅이 받는 번호(`blk`·`item`·`ent`)는 **모든 종류를 합친** 등록 순번이라
//!   [`Content::block`]·[`Content::item`]·[`Content::mob`] 이 그 값을 낸다.
use crate::{block, ent, item, log, reg};
use alloc::string::String;

/// 블록 모양 (클라)
#[derive(Clone, Copy, Debug)]
pub enum BlockLook {
    /// 모양 없음 (기본 모양 — 텍스처 없는 칸)
    None,
    /// 텍스처 한 장을 여섯 면에
    Cube(&'static str),
    /// 모든 상태에 모델 하나 (`.json` ModelFileV1 · `.bbmodel` · `.glb`) + 텍스처
    Model(&'static str, &'static str),
    /// 상태(meta)마다 모델 (순번 = meta) + 텍스처 하나
    PerMeta(&'static [&'static str], &'static str),
}

/// 블록 한 줄
#[derive(Clone, Copy, Debug)]
pub struct Block {
    pub name: &'static str,
    /// 정의 JSON (docs/lanes/mods-v5.md §11·§12 칸). `None` = `reg::block(name)` (기본 정의)
    pub def: Option<&'static str>,
    pub look: BlockLook,
}

impl Block {
    /// 정의 JSON 이 있는 블록 (`""` 이면 이름만 넣은 정의)
    pub const fn new(name: &'static str, def: &'static str) -> Self {
        Block { name, def: Some(def), look: BlockLook::None }
    }
    /// 정의 없이 이름만 (`reg::block`)
    pub const fn basic(name: &'static str) -> Self {
        Block { name, def: None, look: BlockLook::None }
    }
    pub const fn cube(mut self, tex: &'static str) -> Self {
        self.look = BlockLook::Cube(tex);
        self
    }
    pub const fn model(mut self, model: &'static str, tex: &'static str) -> Self {
        self.look = BlockLook::Model(model, tex);
        self
    }
    pub const fn per_meta(mut self, models: &'static [&'static str], tex: &'static str) -> Self {
        self.look = BlockLook::PerMeta(models, tex);
        self
    }
}

/// 아이템 한 줄
#[derive(Clone, Copy, Debug)]
pub struct Item {
    pub name: &'static str,
    /// 정의 JSON (§13 칸). `None` = `reg::item(name)` (모양만 있는 재료)
    pub def: Option<&'static str>,
    /// 그림 PNG (자원 묶음 이름)
    pub tex: Option<&'static str>,
    /// (0.5.2) 종류 — 손상값마다 이름·그림 (정의에 `"subtypes":true`·`"variants"` 를 붙여 등록)
    pub variants: &'static [Variant],
}

/// (0.5.2) 아이템 종류 하나: 손상값(0..32767) · 보이는 이름 · (있으면) 그림 PNG.
/// 원본 포지의 `getHasSubtypes`+`getUnlocalizedName(stack)`+`getIconFromDamage` 를 한 줄로
#[derive(Clone, Copy, Debug)]
pub struct Variant {
    pub damage: u16,
    pub display: &'static str,
    pub tex: Option<&'static str>,
    /// `texture()` 가 넣는 `item::model_meta` 함수. 표에 그림 있는 종류가 없으면 이 함수가 안 붙어
    /// wasm 에 `mc_item.model_meta` import 가 생기지 않는다 (옛 게임에서도 그대로 도는 모드 — decl 표만 쓰는 모드 포함)
    #[doc(hidden)]
    pub tex_fn: Option<fn(&str, u16, &str) -> bool>,
}

/// wasm 에서는 진짜 `item::model_meta`. 호스트(SDK 단위 시험)에는 그 import 가 없어 빈 함수
#[cfg(target_arch = "wasm32")]
const MODEL_META: fn(&str, u16, &str) -> bool = item::model_meta;
#[cfg(not(target_arch = "wasm32"))]
const MODEL_META: fn(&str, u16, &str) -> bool = model_meta_host;
#[cfg(not(target_arch = "wasm32"))]
fn model_meta_host(_: &str, _: u16, _: &str) -> bool {
    false
}

impl Variant {
    pub const fn new(damage: u16, display: &'static str) -> Self {
        Variant { damage, display, tex: None, tex_fn: None }
    }
    /// 이 종류만의 그림 (`item::model_meta`). 없으면 아이템 그림(`Item::texture`)
    pub const fn texture(mut self, png: &'static str) -> Self {
        self.tex = Some(png);
        self.tex_fn = Some(MODEL_META);
        self
    }
}

impl Item {
    pub const fn new(name: &'static str, def: &'static str) -> Self {
        Item { name, def: Some(def), tex: None, variants: &[] }
    }
    pub const fn basic(name: &'static str) -> Self {
        Item { name, def: None, tex: None, variants: &[] }
    }
    pub const fn texture(mut self, png: &'static str) -> Self {
        self.tex = Some(png);
        self
    }
    /// (0.5.2) 종류들. 순서 = 크리에이티브 탭에 펼쳐지는 순서. 손상값은 겹치면 안 된다 (컴파일 때 검사)
    pub const fn variants(mut self, v: &'static [Variant]) -> Self {
        self.variants = v;
        self
    }
}

/// 몹 한 줄
#[derive(Clone, Copy, Debug)]
pub struct Mob {
    pub name: &'static str,
    /// 정의 JSON (§14 칸)
    pub def: &'static str,
    /// (모델, 텍스처)
    pub model: Option<(&'static str, &'static str)>,
    /// (클립 파일, idle, walk) — 빈 글이면 없음
    pub clips: (&'static str, &'static str, &'static str),
    /// 크기 배율 (1.0 이면 적지 않음)
    pub scale: f32,
}

impl Mob {
    pub const fn new(name: &'static str, def: &'static str) -> Self {
        Mob { name, def, model: None, clips: ("", "", ""), scale: 1.0 }
    }
    pub const fn model(mut self, model: &'static str, tex: &'static str) -> Self {
        self.model = Some((model, tex));
        self
    }
    pub const fn clips(mut self, file: &'static str, idle: &'static str, walk: &'static str) -> Self {
        self.clips = (file, idle, walk);
        self
    }
    pub const fn scale(mut self, s: f32) -> Self {
        self.scale = s;
        self
    }
}

/// 모드 콘텐츠 전체
#[derive(Clone, Copy, Debug)]
pub struct Content {
    pub blocks: &'static [Block],
    pub items: &'static [Item],
    pub mobs: &'static [Mob],
    /// 조합법 JSON (§13)
    pub recipes: &'static [&'static str],
    /// 크리에이티브 탭 JSON (§16)
    pub tabs: &'static [&'static str],
}

impl Default for Content {
    fn default() -> Self {
        Self::new()
    }
}

impl Content {
    pub const fn new() -> Self {
        Content { blocks: &[], items: &[], mobs: &[], recipes: &[], tabs: &[] }
    }
    pub const fn blocks(mut self, b: &'static [Block]) -> Self {
        self.blocks = b;
        self
    }
    pub const fn items(mut self, i: &'static [Item]) -> Self {
        self.items = i;
        self
    }
    pub const fn mobs(mut self, m: &'static [Mob]) -> Self {
        self.mobs = m;
        self
    }
    pub const fn recipes(mut self, r: &'static [&'static str]) -> Self {
        self.recipes = r;
        self
    }
    pub const fn tabs(mut self, t: &'static [&'static str]) -> Self {
        self.tabs = t;
        self
    }

    /// 블록 `name` 의 훅 번호 (`srvblock::Hook::blk`). 표에 없으면 멈춘다 (const 로 쓰면 컴파일 때)
    pub const fn block(&self, name: &str) -> u32 {
        let mut i = 0;
        while i < self.blocks.len() {
            if str_eq(self.blocks[i].name, name) {
                return i as u32;
            }
            i += 1;
        }
        panic!("decl: 표에 그런 블록이 없다");
    }

    /// 아이템 `name` 의 훅 번호 (`srvitem::Hook::item`)
    pub const fn item(&self, name: &str) -> u32 {
        let mut i = 0;
        while i < self.items.len() {
            if str_eq(self.items[i].name, name) {
                return (self.blocks.len() + i) as u32;
            }
            i += 1;
        }
        panic!("decl: 표에 그런 아이템이 없다");
    }

    /// 몹 `name` 의 훅 번호 (`srvent::Hook::ent`)
    pub const fn mob(&self, name: &str) -> u32 {
        let mut i = 0;
        while i < self.mobs.len() {
            if str_eq(self.mobs[i].name, name) {
                return (self.blocks.len() + self.items.len() + i) as u32;
            }
            i += 1;
        }
        panic!("decl: 표에 그런 몹이 없다");
    }

    /// 표 검사 ([`mc189_content!`](crate::mc189_content) 가 const 로 부른다): 이름 글자 `[a-z0-9_./]{1,64}`, 종류를 넘어 겹치는 이름,
    /// 정의 JSON 이 `{` 로 시작하는지, 정의에 `"name"` 이 있으면 표 이름과 같은지, 상태별 모델 수 ≤ 16
    pub const fn check(&self) {
        let total = self.blocks.len() + self.items.len() + self.mobs.len();
        if total > 4096 {
            panic!("decl: 등록은 모드당 4096 개까지");
        }
        let mut i = 0;
        while i < total {
            let (n, def) = self.nth(i);
            check_name(n);
            if let Some(d) = def {
                check_def(n, d);
            }
            let mut j = 0;
            while j < i {
                if str_eq(self.nth(j).0, n) {
                    panic!("decl: 같은 이름이 두 번 나온다 (블록·아이템·몹은 이름을 같이 쓴다)");
                }
                j += 1;
            }
            i += 1;
        }
        let mut b = 0;
        while b < self.blocks.len() {
            if let BlockLook::PerMeta(m, _) = self.blocks[b].look {
                if m.is_empty() || m.len() > 16 {
                    panic!("decl: per_meta 모델은 1..16 개 (meta 0..15)");
                }
            }
            b += 1;
        }
        let mut it = 0;
        while it < self.items.len() {
            let v = self.items[it].variants;
            if v.len() > 256 {
                panic!("decl: 종류(variants)는 아이템당 256 개까지");
            }
            let mut a = 0;
            while a < v.len() {
                if v[a].damage > 32767 {
                    panic!("decl: 종류 손상값은 0..32767");
                }
                let n = v[a].display.len();
                if n == 0 {
                    panic!("decl: 종류 이름(display)이 비었다");
                }
                let mut b = 0;
                while b < a {
                    if v[a].damage == v[b].damage {
                        panic!("decl: 같은 종류 손상값이 두 번 나온다");
                    }
                    b += 1;
                }
                a += 1;
            }
            if !v.is_empty() {
                if let Some(d) = self.items[it].def {
                    if find_key(d.as_bytes(), b"variants").is_some() {
                        panic!("decl: variants 를 정의 JSON 과 .variants() 에 같이 적었다 (하나만)");
                    }
                }
            }
            it += 1;
        }
        if self.recipes.len() > 1024 {
            panic!("decl: 조합법은 모드당 1024 개까지");
        }
    }

    const fn nth(&self, i: usize) -> (&'static str, Option<&'static str>) {
        if i < self.blocks.len() {
            return (self.blocks[i].name, self.blocks[i].def);
        }
        let i = i - self.blocks.len();
        if i < self.items.len() {
            return (self.items[i].name, self.items[i].def);
        }
        let i = i - self.items.len();
        (self.mobs[i].name, Some(self.mobs[i].def))
    }

    /// 등록 (`mc_common_init` 안 — 클라·서버 양쪽에서 같은 순서). 틀린 줄은 로그(`decl: …`)를 남기고 넘어간다. 실패 수를 돌려준다
    pub fn common(&self) -> usize {
        let mut bad = 0;
        let mut want = 0u32;
        let mut note = |kind: &str, name: &str, r: Option<u32>, want: &mut u32| {
            match r {
                Some(n) if n == *want => {}
                Some(n) => {
                    log(&cat(&["decl: ", kind, " `", name, "` 번호가 ", &num(n as i64), " (표 순서로는 ", &num(*want as i64), ") — 표 밖에서 reg::* 를 먼저 불렀나?"]));
                }
                None => {
                    bad += 1;
                    log(&cat(&["decl: ", kind, " `", name, "` 등록 실패 (게임 로그 [mods]/[v5] 에 까닭)"]));
                }
            }
            *want += 1;
        };
        for b in self.blocks {
            let r = match b.def {
                Some(d) => reg::block_def(&with_name(b.name, d)),
                None => reg::block(b.name),
            };
            note("블록", b.name, r, &mut want);
        }
        for it in self.items {
            let r = match (it.def, it.variants.is_empty()) {
                (Some(d), true) => reg::item_def(&with_name(it.name, d)),
                (None, true) => reg::item(it.name),
                (d, false) => reg::item_def(&with_variants(&with_name(it.name, d.unwrap_or("")), it.variants)),
            };
            note("아이템", it.name, r, &mut want);
        }
        for m in self.mobs {
            let r = reg::entity_def(&with_name(m.name, m.def));
            note("몹", m.name, r, &mut want);
        }
        for (k, r) in self.recipes.iter().enumerate() {
            if reg::recipe(r).is_none() {
                bad += 1;
                log(&cat(&["decl: 조합법 ", &num(k as i64), " 번 등록 실패"]));
            }
        }
        for (k, t) in self.tabs.iter().enumerate() {
            if reg::creative_tab(t).is_none() {
                bad += 1;
                log(&cat(&["decl: 크리에이티브 탭 ", &num(k as i64), " 번 실패"]));
            }
        }
        bad
    }

    /// 모양 (`mc_client_init` 안 — 클라만). 실패 수를 돌려준다
    pub fn client(&self) -> usize {
        let mut bad = 0;
        let mut ok = |kind: &str, name: &str, r: bool| {
            if !r {
                bad += 1;
                log(&cat(&["decl: ", kind, " `", name, "` 모양 실패 (자원 묶음 mc189_res! 에 그 파일이 있나?)"]));
            }
        };
        for b in self.blocks {
            match b.look {
                BlockLook::None => {}
                BlockLook::Cube(t) => ok("블록", b.name, block::model(b.name, None, "", t)),
                BlockLook::Model(m, t) => ok("블록", b.name, block::model(b.name, None, m, t)),
                BlockLook::PerMeta(ms, t) => {
                    for (meta, m) in ms.iter().enumerate() {
                        ok("블록", b.name, block::model(b.name, Some(meta as u8), m, t));
                    }
                }
            }
        }
        for it in self.items {
            if let Some(t) = it.tex {
                ok("아이템", it.name, item::model(it.name, t));
            }
            for v in it.variants {
                if let (Some(t), Some(f)) = (v.tex, v.tex_fn) {
                    ok("아이템 종류", it.name, f(it.name, v.damage, t));
                }
            }
        }
        for m in self.mobs {
            if let Some((model, tex)) = m.model {
                ok("몹", m.name, ent::model_json(&mob_json(m, model, tex)));
            }
        }
        bad
    }
}

/// 글 잇기 (형식 코드 없이 — 모드 크기를 안 키운다)
fn cat(parts: &[&str]) -> String {
    let mut s = String::new();
    for p in parts {
        s.push_str(p);
    }
    s
}

/// 정수 글자 (형식 코드 없이)
fn num(v: i64) -> String {
    let mut b = [0u8; 24];
    let mut n = 0;
    let mut u = v.unsigned_abs();
    loop {
        b[n] = b'0' + (u % 10) as u8;
        n += 1;
        u /= 10;
        if u == 0 {
            break;
        }
    }
    let mut s = String::new();
    if v < 0 {
        s.push('-');
    }
    while n > 0 {
        n -= 1;
        s.push(b[n] as char);
    }
    s
}

fn push_q(s: &mut String, v: &str) {
    s.push('"');
    for c in v.chars() {
        if c == '"' || c == '\\' {
            s.push('\\');
        }
        s.push(c);
    }
    s.push('"');
}

/// 몹 모양 JSON
pub fn mob_json(m: &Mob, model: &str, tex: &str) -> String {
    let mut s = String::from("{\"entity\":");
    push_q(&mut s, m.name);
    s.push_str(",\"model\":");
    push_q(&mut s, model);
    s.push_str(",\"texture\":");
    push_q(&mut s, tex);
    for (k, v) in [("clips", m.clips.0), ("idle", m.clips.1), ("walk", m.clips.2)] {
        if !v.is_empty() {
            s.push_str(",\"");
            s.push_str(k);
            s.push_str("\":");
            push_q(&mut s, v);
        }
    }
    if m.scale != 1.0 {
        // 형식 코드(실수 글자)를 끌어오지 않게 소수 셋째 자리까지 손으로
        let milli = (m.scale * 1000.0 + if m.scale < 0.0 { -0.5 } else { 0.5 }) as i64;
        s.push_str(",\"scale\":");
        if milli < 0 {
            s.push('-');
        }
        let a = milli.unsigned_abs();
        s.push_str(&num((a / 1000) as i64));
        if a % 1000 != 0 {
            let f = num((a % 1000 + 1000) as i64); // "1xyz"
            s.push('.');
            s.push_str(f[1..].trim_end_matches('0'));
        }
    }
    s.push('}');
    s
}

/// 정의 JSON 에 `"name"` 이 없으면 맨 앞에 넣는다 (`""`·`{}` 이면 `{"name":"…"}`)
pub fn with_name(name: &str, def: &str) -> String {
    let t = def.trim();
    if find_name(t.as_bytes()).is_some() {
        return String::from(t);
    }
    let body = t.strip_prefix('{').map(str::trim_start).unwrap_or("}");
    let mut s = String::from("{\"name\":");
    push_q(&mut s, name);
    if !body.starts_with('}') {
        s.push(',');
    }
    s.push_str(body);
    s
}

/// (0.5.2) 정의 JSON(`with_name` 결과, `{` 로 시작) 끝에 `"subtypes":true`(없으면)·`"variants":[…]` 를 붙인다
pub fn with_variants(def: &str, vs: &[Variant]) -> String {
    let t = def.trim();
    let body = t.strip_suffix('}').unwrap_or(t).trim_end();
    let mut s = String::from(body);
    let empty = body.ends_with('{');
    if find_key(t.as_bytes(), b"subtypes").is_none() {
        if !empty {
            s.push(',');
        }
        s.push_str("\"subtypes\":true");
    }
    s.push_str(",\"variants\":[");
    for (k, v) in vs.iter().enumerate() {
        if k > 0 {
            s.push(',');
        }
        s.push_str("{\"damage\":");
        s.push_str(&num(v.damage as i64));
        s.push_str(",\"display\":");
        push_q(&mut s, v.display);
        s.push('}');
    }
    s.push_str("]}");
    s
}

const fn str_eq(a: &str, b: &str) -> bool {
    bytes_eq(a.as_bytes(), b.as_bytes())
}

const fn bytes_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

const fn check_name(n: &str) {
    let b = n.as_bytes();
    if b.is_empty() || b.len() > 64 {
        panic!("decl: 이름은 1..64 바이트");
    }
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_' || c == b'.' || c == b'/') {
            panic!("decl: 이름은 [a-z0-9_./] 만 (대문자·빈칸·하이픈 안 됨)");
        }
        i += 1;
    }
}

/// 맨 위 단계의 `"name"` 칸 값 자리 (시작, 끝). 깊이 1 의 키만 본다
const fn find_name(b: &[u8]) -> Option<(usize, usize)> {
    find_key(b, b"name")
}

/// 맨 위 단계(깊이 1)의 키 `key` 값 자리 (문자열이면 따옴표 안 (시작, 끝), 아니면 (자리, 자리))
const fn find_key(b: &[u8], key: &[u8]) -> Option<(usize, usize)> {
    let mut depth = 0i32;
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == b'"' {
            // 문자열 하나 건너뛰기
            let start = i + 1;
            let mut j = start;
            while j < b.len() && b[j] != b'"' {
                if b[j] == b'\\' {
                    j += 1;
                }
                j += 1;
            }
            // 키인가 (깊이 1, 뒤에 :)
            let mut k = j + 1;
            while k < b.len() && (b[k] == b' ' || b[k] == b'\n' || b[k] == b'\t' || b[k] == b'\r') {
                k += 1;
            }
            if depth == 1 && k < b.len() && b[k] == b':' && j <= b.len() && key_at(b, start, j, key) {
                k += 1;
                while k < b.len() && (b[k] == b' ' || b[k] == b'\n' || b[k] == b'\t' || b[k] == b'\r') {
                    k += 1;
                }
                if k < b.len() && b[k] == b'"' {
                    let vs = k + 1;
                    let mut ve = vs;
                    while ve < b.len() && b[ve] != b'"' {
                        ve += 1;
                    }
                    return Some((vs, ve));
                }
                return Some((k, k));
            }
            i = j + 1;
            continue;
        }
        if c == b'{' || c == b'[' {
            depth += 1;
        } else if c == b'}' || c == b']' {
            depth -= 1;
        }
        i += 1;
    }
    None
}

const fn key_at(b: &[u8], start: usize, end: usize, key: &[u8]) -> bool {
    if end - start != key.len() {
        return false;
    }
    let mut i = 0;
    while i < key.len() {
        if b[start + i] != key[i] {
            return false;
        }
        i += 1;
    }
    true
}

const fn check_def(name: &str, def: &str) {
    let b = def.as_bytes();
    let mut s = 0;
    while s < b.len() && (b[s] == b' ' || b[s] == b'\n' || b[s] == b'\t' || b[s] == b'\r') {
        s += 1;
    }
    if s == b.len() {
        return; // 빈 정의
    }
    if b[s] != b'{' {
        panic!("decl: 정의 JSON 은 `{{` 로 시작해야 한다 (빈 글 \"\" 이면 기본 정의)");
    }
    if let Some((vs, ve)) = find_name(b) {
        let (_, tail) = b.split_at(vs);
        let (v, _) = tail.split_at(ve - vs);
        if !bytes_eq(v, name.as_bytes()) {
            panic!("decl: 정의 JSON 의 \"name\" 이 표의 이름과 다르다 (정의에서 name 을 빼도 된다)");
        }
    }
}

/// 콘텐츠 표를 컴파일 때 검사한다 — `mc189_content!(CONTENT);`
#[macro_export]
macro_rules! mc189_content {
    ($c:path) => {
        const _: () = $c.check();
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    const C: Content = Content::new()
        .blocks(&[Block::new("lamp", r#"{"light":15}"#).cube("l.png"), Block::basic("plain")])
        .items(&[Item::new("gem", r#"{"name":"gem","display":"보석"}"#), Item::basic("dust")])
        .mobs(&[Mob::new("puff", "").model("p.bbmodel", "p.png").clips("p.json", "idle", "")]);
    crate::mc189_content!(C);
    const LAMP: u32 = C.block("lamp");
    const GEM: u32 = C.item("gem");
    const PUFF: u32 = C.mob("puff");

    #[test]
    fn 번호는_모든_종류를_합친_등록_순번() {
        assert_eq!((LAMP, C.block("plain"), GEM, C.item("dust"), PUFF), (0, 1, 2, 3, 4));
    }

    #[test]
    fn 이름_넣기() {
        assert_eq!(with_name("lamp", r#"{"light":15}"#), r#"{"name":"lamp","light":15}"#);
        assert_eq!(with_name("lamp", " { \"light\":15}"), r#"{"name":"lamp","light":15}"#);
        assert_eq!(with_name("lamp", ""), r#"{"name":"lamp"}"#);
        assert_eq!(with_name("lamp", "{}"), r#"{"name":"lamp"}"#);
        assert_eq!(with_name("gem", r#"{"name":"gem","x":1}"#), r#"{"name":"gem","x":1}"#);
        // 안쪽 단계의 name 은 맨 위 name 이 아니다
        assert_eq!(with_name("a", r#"{"drops":[{"name":"b"}]}"#), r#"{"name":"a","drops":[{"name":"b"}]}"#);
    }

    #[test]
    fn 종류_정의_붙이기() {
        const V: &[Variant] = &[Variant::new(3, "애자").texture("a.png"), Variant::new(8, "커넥터 \"입력\"")];
        assert_eq!(
            with_variants(&with_name("obj", ""), V),
            r#"{"name":"obj","subtypes":true,"variants":[{"damage":3,"display":"애자"},{"damage":8,"display":"커넥터 \"입력\""}]}"#
        );
        assert_eq!(
            with_variants(&with_name("obj", r#"{"subtypes":true,"stack":16}"#), &V[..1]),
            r#"{"name":"obj","subtypes":true,"stack":16,"variants":[{"damage":3,"display":"애자"}]}"#
        );
        assert!(find_key(br#"{"a":{"variants":1}}"#, b"variants").is_none(), "안쪽 키는 아니다");
        assert!(find_key(br#"{"variants":[]}"#, b"variants").is_some());
        const C2: Content = Content::new().items(&[Item::new("obj", r#"{"display":"설치물"}"#).texture("o.png").variants(V)]);
        crate::mc189_content!(C2);
        assert_eq!(C2.items[0].variants.len(), 2);
        assert!(V[0].tex_fn.is_some() && V[1].tex_fn.is_none(), "그림 준 종류만 model_meta 를 붙잡는다");
    }

    #[test]
    fn 몹_모양_json() {
        let m = &C.mobs[0];
        let (model, tex) = m.model.unwrap();
        assert_eq!(mob_json(m, model, tex), r#"{"entity":"puff","model":"p.bbmodel","texture":"p.png","clips":"p.json","idle":"idle"}"#);
        let m2 = Mob::new("x", "").scale(1.25);
        assert!(mob_json(&m2, "a", "b").ends_with(r#","scale":1.25}"#));
        assert!(mob_json(&Mob::new("x", "").scale(2.0), "a", "b").ends_with(r#","scale":2}"#));
        assert_eq!((num(-305), num(0)), ("-305".into(), "0".into()));
    }
}
