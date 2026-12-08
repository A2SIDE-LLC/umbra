//! ---- sdkdx ---- 타입 있는 허브 설정 표. [`mc189_settings!`](crate::mc189_settings) 에 JSON 글 대신 이 표를 주면
//! **컴파일 때** 키 겹침·탭 번호·기본값 범위·고를 것 목록을 검사하고, 같은 JSON 을 `mc189-settings` 섹션에 적는다.
//! 읽기도 같은 상수로 하니 키 오타가 생길 자리가 없다.
//!
//! ```ignore
//! use mc189_mod_sdk::settings::{Category, Check, Choice, Color, Icon, Slider, Table};
//! const SHOW: Check = Check::new("show", "표시", true);
//! const SIZE: Choice = Choice::new("size", "크기", &[("1", "작게"), ("2", "보통"), ("3", "크게")], "2").tab(1);
//! const ALPHA: Slider = Slider::new("alpha", "배경 투명도", 0.0, 100.0, 5.0, 60.0).unit("%").tab(1);
//! const COLOR: Color = Color::new("color", "글자 색", 0xFFFFFF).tab(1);
//! const SETTINGS: Table = Table::new(Category::Hud, Icon::Gauge)
//!     .tabs(&["일반", "모양"])
//!     .items(&[SHOW.item(), SIZE.item(), ALPHA.item(), COLOR.item()]);
//! mc189_mod_sdk::mc189_settings!(SETTINGS);
//! // 읽기 (허브가 바꾼 값이 바로 보인다)
//! if SHOW.get() { let a = ALPHA.get(); let c = COLOR.get(); let s = SIZE.get(); }
//! ```
//! 값은 예전처럼 모드 설정 파일의 문자열이다 ([`crate::config`]) — JSON 으로 쓴 옛 모드와 같은 파일·같은 꼴.
use crate::config;
use alloc::string::String;

/// 허브 거르개 탭
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Hud,
    Combat,
    Screen,
    Util,
}

impl Category {
    pub const fn name(self) -> &'static str {
        match self {
            Category::Hud => "hud",
            Category::Combat => "combat",
            Category::Screen => "screen",
            Category::Util => "util",
        }
    }
}

/// 타일 아이콘 (게임 내장 선 아이콘)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Gauge,
    Keyboard,
    Shirt,
    Flask,
    Pin,
    Run,
    Zoom,
    Clock,
    Crosshair,
    Waves,
    Chat,
    Film,
    Map,
    Compass,
    Signal,
    Bolt,
    Eye,
    Cube,
}

impl Icon {
    pub const fn name(self) -> &'static str {
        match self {
            Icon::Gauge => "gauge",
            Icon::Keyboard => "keyboard",
            Icon::Shirt => "shirt",
            Icon::Flask => "flask",
            Icon::Pin => "pin",
            Icon::Run => "run",
            Icon::Zoom => "zoom",
            Icon::Clock => "clock",
            Icon::Crosshair => "crosshair",
            Icon::Waves => "waves",
            Icon::Chat => "chat",
            Icon::Film => "film",
            Icon::Map => "map",
            Icon::Compass => "compass",
            Icon::Signal => "signal",
            Icon::Bolt => "bolt",
            Icon::Eye => "eye",
            Icon::Cube => "cube",
        }
    }
}

/// 항목 종류별 값
#[derive(Clone, Copy, Debug)]
pub enum Kind {
    Check(bool),
    /// 한 덩어리 칸 (options, 기본 값)
    Choice(&'static [(&'static str, &'static str)], &'static str),
    /// 펼침 목록 (options, 기본 값)
    Dropdown(&'static [(&'static str, &'static str)], &'static str),
    /// min, max, step, 기본, 단위
    Slider(f32, f32, f32, f32, &'static str),
    /// 0xRRGGBB
    Color(u32),
    /// LWJGL 키 번호
    Key(i32),
}

/// 표의 한 줄 (손으로 만들지 말고 `Check::item()` 같은 것으로)
#[derive(Clone, Copy, Debug)]
pub struct Item {
    pub key: &'static str,
    pub name: &'static str,
    pub kind: Kind,
    pub tab: u8,
    pub tip: &'static str,
}

macro_rules! common {
    ($t:ident) => {
        impl $t {
            /// 설정 화면 하위 탭 번호 ([`Table::tabs`] 순서)
            pub const fn tab(mut self, t: u8) -> Self {
                self.0.tab = t;
                self
            }
            /// 마우스를 올리면 보이는 짧은 도움말
            pub const fn tip(mut self, t: &'static str) -> Self {
                self.0.tip = t;
                self
            }
            /// 표에 넣을 줄
            pub const fn item(&self) -> Item {
                self.0
            }
            /// 설정 파일 키
            pub const fn key(&self) -> &'static str {
                self.0.key
            }
            /// 설정 파일의 날 값 (없으면 None)
            pub fn raw(&self) -> Option<String> {
                config::get(self.0.key)
            }
            /// 기본값으로 되돌림 (파일에서 지움이 아니라 기본값 글자를 씀)
            pub fn reset(&self) {
                let mut b = [0u8; 32];
                let s = default_text(&self.0.kind, &mut b);
                config::set(self.0.key, s);
            }
        }
    };
}

/// 켜기/끄기 (`"1"`/`"0"`)
#[derive(Clone, Copy, Debug)]
pub struct Check(pub Item);
common!(Check);
impl Check {
    pub const fn new(key: &'static str, name: &'static str, default: bool) -> Self {
        Check(Item { key, name, kind: Kind::Check(default), tab: 0, tip: "" })
    }
    pub fn get(&self) -> bool {
        let Kind::Check(d) = self.0.kind else { return false };
        match self.raw() {
            Some(v) => matches!(v.trim(), "1" | "true"),
            None => d,
        }
    }
    pub fn set(&self, on: bool) {
        config::set(self.0.key, if on { "1" } else { "0" });
    }
}

/// 몇 개 중 하나 (한 덩어리 칸). 값은 options 의 왼쪽 글자
#[derive(Clone, Copy, Debug)]
pub struct Choice(pub Item);
common!(Choice);
impl Choice {
    pub const fn new(key: &'static str, name: &'static str, options: &'static [(&'static str, &'static str)], default: &'static str) -> Self {
        Choice(Item { key, name, kind: Kind::Choice(options, default), tab: 0, tip: "" })
    }
    /// 펼침 목록 모양으로 (값·읽기는 같다)
    pub const fn dropdown(mut self) -> Self {
        if let Kind::Choice(o, d) = self.0.kind {
            self.0.kind = Kind::Dropdown(o, d);
        }
        self
    }
    fn opts(&self) -> (&'static [(&'static str, &'static str)], &'static str) {
        match self.0.kind {
            Kind::Choice(o, d) | Kind::Dropdown(o, d) => (o, d),
            _ => (&[], ""),
        }
    }
    /// 고른 값 (options 에 없는 값이 파일에 있으면 기본값)
    pub fn get(&self) -> &'static str {
        let (o, d) = self.opts();
        let v = self.raw();
        o.iter().find(|(k, _)| Some(*k) == v.as_deref().map(str::trim)).map(|(k, _)| *k).unwrap_or(d)
    }
    /// 고른 값의 순번 (options 안)
    pub fn index(&self) -> usize {
        let (o, _) = self.opts();
        let v = self.get();
        o.iter().position(|(k, _)| *k == v).unwrap_or(0)
    }
    /// options 안 값만 받는다 (모르는 값이면 false)
    pub fn set(&self, v: &str) -> bool {
        let (o, _) = self.opts();
        if !o.iter().any(|(k, _)| *k == v) {
            return false;
        }
        config::set(self.0.key, v);
        true
    }
}

/// 미끄럼 막대 (값은 f32, 소수 셋째 자리까지 표에 적힌다)
#[derive(Clone, Copy, Debug)]
pub struct Slider(pub Item);
common!(Slider);
impl Slider {
    pub const fn new(key: &'static str, name: &'static str, min: f32, max: f32, step: f32, default: f32) -> Self {
        Slider(Item { key, name, kind: Kind::Slider(min, max, step, default, ""), tab: 0, tip: "" })
    }
    /// 값 옆 단위 글자 (6 글자까지)
    pub const fn unit(mut self, u: &'static str) -> Self {
        if let Kind::Slider(a, b, s, d, _) = self.0.kind {
            self.0.kind = Kind::Slider(a, b, s, d, u);
        }
        self
    }
    /// 값 (범위 밖이면 범위 안으로, 못 읽으면 기본값)
    pub fn get(&self) -> f32 {
        let Kind::Slider(min, max, _, d, _) = self.0.kind else { return 0.0 };
        self.raw().and_then(|v| v.trim().parse::<f32>().ok()).filter(|v| v.is_finite()).unwrap_or(d).clamp(min, max)
    }
    pub fn get_i32(&self) -> i32 {
        let v = self.get();
        (if v < 0.0 { v - 0.5 } else { v + 0.5 }) as i32
    }
    pub fn set(&self, v: f32) {
        let mut b = [0u8; 32];
        let n = write_f32(v, &mut b, 0);
        config::set(self.0.key, core::str::from_utf8(&b[..n]).unwrap_or("0"));
    }
}

/// 색 (`"#rrggbb"`)
#[derive(Clone, Copy, Debug)]
pub struct Color(pub Item);
common!(Color);
impl Color {
    pub const fn new(key: &'static str, name: &'static str, default_rgb: u32) -> Self {
        Color(Item { key, name, kind: Kind::Color(default_rgb & 0xFF_FFFF), tab: 0, tip: "" })
    }
    /// 0xRRGGBB
    pub fn get(&self) -> u32 {
        let Kind::Color(d) = self.0.kind else { return 0 };
        self.raw().and_then(|v| parse_hex(v.trim())).unwrap_or(d)
    }
    /// 0xAARRGGBB (그리기 함수에 바로)
    pub fn argb(&self, alpha: u8) -> u32 {
        (alpha as u32) << 24 | self.get()
    }
    pub fn set(&self, rgb: u32) {
        let mut b = [0u8; 7];
        let n = write_hex(rgb, &mut b, 0);
        config::set(self.0.key, core::str::from_utf8(&b[..n]).unwrap_or("#ffffff"));
    }
}

/// 키 (LWJGL 번호). 게임 조작 설정에 나오는 키는 [`crate::keys::register`] 를 쓰고, 이것은 허브 설정 안 키 칸
#[derive(Clone, Copy, Debug)]
pub struct Key(pub Item);
common!(Key);
impl Key {
    pub const fn new(key: &'static str, name: &'static str, default_code: i32) -> Self {
        Key(Item { key, name, kind: Kind::Key(default_code), tab: 0, tip: "" })
    }
    pub fn get(&self) -> i32 {
        let Kind::Key(d) = self.0.kind else { return 0 };
        self.raw().and_then(|v| v.trim().parse().ok()).unwrap_or(d)
    }
    pub fn set(&self, code: i32) {
        let mut b = [0u8; 12];
        let n = write_i64(code as i64, &mut b, 0);
        config::set(self.0.key, core::str::from_utf8(&b[..n]).unwrap_or("0"));
    }
}

/// 설정 표 전체
#[derive(Clone, Copy, Debug)]
pub struct Table {
    pub category: Option<Category>,
    pub icon: Option<Icon>,
    pub tabs: &'static [&'static str],
    pub items: &'static [Item],
}

impl Table {
    pub const fn new(category: Category, icon: Icon) -> Self {
        Table { category: Some(category), icon: Some(icon), tabs: &[], items: &[] }
    }
    /// 거르개·아이콘 없이 (「전체」 탭에만)
    pub const fn plain() -> Self {
        Table { category: None, icon: None, tabs: &[], items: &[] }
    }
    pub const fn tabs(mut self, t: &'static [&'static str]) -> Self {
        self.tabs = t;
        self
    }
    pub const fn items(mut self, i: &'static [Item]) -> Self {
        self.items = i;
        self
    }

    /// 표가 맞는지 (틀리면 컴파일 때 멈춘다 — `mc189_settings!` 가 const 로 부른다). 게임 쪽 한도(meta.rs parse_settings)와 같다
    pub const fn check(&self) {
        if self.items.len() > 64 {
            panic!("설정 항목은 64 개까지");
        }
        if self.tabs.len() > 8 {
            panic!("설정 탭은 8 개까지");
        }
        let mut i = 0;
        while i < self.items.len() {
            let it = &self.items[i];
            let k = it.key.as_bytes();
            if k.is_empty() || k.len() > 64 {
                panic!("설정 키는 1..64 바이트");
            }
            let mut c = 0;
            while c < k.len() {
                let b = k[c];
                if !(b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'.') {
                    panic!("설정 키는 [a-z0-9_.] 만");
                }
                c += 1;
            }
            let mut j = 0;
            while j < i {
                if str_eq(self.items[j].key, it.key) {
                    panic!("설정 키가 두 번 나온다");
                }
                j += 1;
            }
            if it.tab as usize >= if self.tabs.is_empty() { 1 } else { self.tabs.len() } {
                panic!("설정 항목의 tab 번호가 tabs 밖이다");
            }
            match it.kind {
                Kind::Choice(o, d) | Kind::Dropdown(o, d) => {
                    if o.is_empty() || o.len() > 12 {
                        panic!("choice·dropdown 의 고를 것은 1..12 개");
                    }
                    let mut found = false;
                    let mut j = 0;
                    while j < o.len() {
                        if str_eq(o[j].0, d) {
                            found = true;
                        }
                        let mut m = 0;
                        while m < j {
                            if str_eq(o[m].0, o[j].0) {
                                panic!("choice·dropdown 의 값이 두 번 나온다");
                            }
                            m += 1;
                        }
                        j += 1;
                    }
                    if !found {
                        panic!("choice·dropdown 의 기본값이 고를 것 안에 없다");
                    }
                }
                Kind::Slider(min, max, step, d, _) => {
                    if !(min < max) {
                        panic!("slider 는 min < max");
                    }
                    if !(step > 0.0) {
                        panic!("slider 는 step > 0");
                    }
                    if d < min || d > max {
                        panic!("slider 기본값이 범위 밖이다");
                    }
                }
                Kind::Color(_) | Kind::Check(_) | Kind::Key(_) => {}
            }
            i += 1;
        }
    }

    /// JSON 길이 (바이트)
    pub const fn json_len(&self) -> usize {
        let mut w = W::<0> { b: [0; 0], at: 0, count: true };
        w = write_table(w, self);
        w.at
    }

    /// JSON 바이트 (N = [`json_len`](Self::json_len))
    pub const fn json<const N: usize>(&self) -> [u8; N] {
        let mut w = W::<N> { b: [0; N], at: 0, count: false };
        w = write_table(w, self);
        if w.at != N {
            panic!("json 길이가 안 맞는다");
        }
        w.b
    }
}

const fn str_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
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

/// const 쓰개 — count 이면 길이만 센다
struct W<const N: usize> {
    b: [u8; N],
    at: usize,
    count: bool,
}

impl<const N: usize> W<N> {
    const fn byte(mut self, c: u8) -> Self {
        if !self.count {
            self.b[self.at] = c;
        }
        self.at += 1;
        self
    }
    const fn raw(mut self, s: &str) -> Self {
        let s = s.as_bytes();
        let mut i = 0;
        while i < s.len() {
            self = self.byte(s[i]);
            i += 1;
        }
        self
    }
    /// JSON 문자열 (따옴표 포함, `"`·`\`·제어 글자 이스케이프)
    const fn qstr(mut self, s: &str) -> Self {
        self = self.byte(b'"');
        let s = s.as_bytes();
        let mut i = 0;
        while i < s.len() {
            let c = s[i];
            if c == b'"' || c == b'\\' {
                self = self.byte(b'\\').byte(c);
            } else if c < 0x20 {
                const HEX: &[u8; 16] = b"0123456789abcdef";
                self = self.raw("\\u00").byte(HEX[(c >> 4) as usize]).byte(HEX[(c & 15) as usize]);
            } else {
                self = self.byte(c);
            }
            i += 1;
        }
        self.byte(b'"')
    }
    const fn int(mut self, v: i64) -> Self {
        let mut buf = [0u8; 24];
        let n = write_i64(v, &mut buf, 0);
        let mut i = 0;
        while i < n {
            self = self.byte(buf[i]);
            i += 1;
        }
        self
    }
    const fn num(mut self, v: f32) -> Self {
        let mut buf = [0u8; 32];
        let n = write_f32(v, &mut buf, 0);
        let mut i = 0;
        while i < n {
            self = self.byte(buf[i]);
            i += 1;
        }
        self
    }
    const fn field(self, first: bool, k: &str) -> Self {
        let s = if first { self } else { self.byte(b',') };
        s.qstr(k).byte(b':')
    }
}

const fn write_table<const N: usize>(mut w: W<N>, t: &Table) -> W<N> {
    w = w.byte(b'{');
    let mut first = true;
    if let Some(c) = t.category {
        w = w.field(first, "category").qstr(c.name());
        first = false;
    }
    if let Some(i) = t.icon {
        w = w.field(first, "icon").qstr(i.name());
        first = false;
    }
    if !t.tabs.is_empty() {
        w = w.field(first, "tabs").byte(b'[');
        let mut i = 0;
        while i < t.tabs.len() {
            if i > 0 {
                w = w.byte(b',');
            }
            w = w.qstr(t.tabs[i]);
            i += 1;
        }
        w = w.byte(b']');
        first = false;
    }
    w = w.field(first, "items").byte(b'[');
    let mut i = 0;
    while i < t.items.len() {
        if i > 0 {
            w = w.byte(b',');
        }
        w = write_item(w, &t.items[i]);
        i += 1;
    }
    w.raw("]}")
}

const fn write_opts<const N: usize>(mut w: W<N>, o: &[(&str, &str)]) -> W<N> {
    w = w.field(false, "options").byte(b'[');
    let mut i = 0;
    while i < o.len() {
        if i > 0 {
            w = w.byte(b',');
        }
        w = w.byte(b'[').qstr(o[i].0).byte(b',').qstr(o[i].1).byte(b']');
        i += 1;
    }
    w.byte(b']')
}

const fn write_item<const N: usize>(mut w: W<N>, it: &Item) -> W<N> {
    w = w.byte(b'{').field(true, "key").qstr(it.key).field(false, "name").qstr(it.name);
    let mut b = [0u8; 32];
    let d = default_text(&it.kind, &mut b);
    match it.kind {
        Kind::Check(_) => w = w.field(false, "type").qstr("check"),
        Kind::Choice(o, _) => w = write_opts(w.field(false, "type").qstr("choice"), o),
        Kind::Dropdown(o, _) => w = write_opts(w.field(false, "type").qstr("dropdown"), o),
        Kind::Slider(min, max, step, _, unit) => {
            w = w.field(false, "type").qstr("slider").field(false, "min").num(min).field(false, "max").num(max).field(false, "step").num(step);
            if !unit.is_empty() {
                w = w.field(false, "unit").qstr(unit);
            }
        }
        Kind::Color(_) => w = w.field(false, "type").qstr("color"),
        Kind::Key(_) => w = w.field(false, "type").qstr("key"),
    }
    w = w.field(false, "default").qstr(d);
    if it.tab != 0 {
        w = w.field(false, "tab").int(it.tab as i64);
    }
    if !it.tip.is_empty() {
        w = w.field(false, "tip").qstr(it.tip);
    }
    w.byte(b'}')
}

/// 기본값 글자 (b 에 써서 그 조각을 돌려준다)
const fn default_text<'a>(k: &Kind, b: &'a mut [u8]) -> &'a str {
    let n = match *k {
        Kind::Check(on) => {
            b[0] = if on { b'1' } else { b'0' };
            1
        }
        Kind::Choice(_, d) | Kind::Dropdown(_, d) => return d,
        Kind::Slider(_, _, _, d, _) => write_f32(d, b, 0),
        Kind::Color(c) => write_hex(c, b, 0),
        Kind::Key(c) => write_i64(c as i64, b, 0),
    };
    let (head, _) = b.split_at(n);
    match core::str::from_utf8(head) {
        Ok(s) => s,
        Err(_) => "",
    }
}

const fn write_i64(v: i64, b: &mut [u8], at: usize) -> usize {
    let mut at = at;
    let mut u = if v < 0 {
        b[at] = b'-';
        at += 1;
        (v as i128).unsigned_abs()
    } else {
        v as u128
    };
    let mut tmp = [0u8; 24];
    let mut n = 0;
    loop {
        tmp[n] = b'0' + (u % 10) as u8;
        n += 1;
        u /= 10;
        if u == 0 {
            break;
        }
    }
    while n > 0 {
        n -= 1;
        b[at] = tmp[n];
        at += 1;
    }
    at
}

/// 소수 셋째 자리까지 (끝 0 은 뺀다): 60 → "60", 0.25 → "0.25"
const fn write_f32(v: f32, b: &mut [u8], at: usize) -> usize {
    let neg = v < 0.0;
    let a = if neg { -v } else { v };
    let milli = (a * 1000.0 + 0.5) as i64;
    let mut at = at;
    if neg && milli != 0 {
        b[at] = b'-';
        at += 1;
    }
    at = write_i64(milli / 1000, b, at);
    let mut frac = milli % 1000;
    if frac != 0 {
        b[at] = b'.';
        at += 1;
        let mut div = 100;
        while frac != 0 {
            b[at] = b'0' + (frac / div) as u8;
            at += 1;
            frac %= div;
            div /= 10;
        }
    }
    at
}

const fn write_hex(rgb: u32, b: &mut [u8], at: usize) -> usize {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    b[at] = b'#';
    let mut i = 0;
    while i < 6 {
        b[at + 1 + i] = HEX[((rgb >> (20 - 4 * i)) & 15) as usize];
        i += 1;
    }
    at + 7
}

fn parse_hex(s: &str) -> Option<u32> {
    let h = s.strip_prefix('#')?;
    if h.len() != 6 {
        return None;
    }
    u32::from_str_radix(h, 16).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHOW: Check = Check::new("show", "표시", true);
    const SIZE: Choice = Choice::new("size", "크기 \"큰\"", &[("1", "작게"), ("2", "보통"), ("3", "크게")], "2").tab(1);
    const ALPHA: Slider = Slider::new("alpha", "배경 투명도", 0.0, 100.0, 5.0, 60.0).unit("%").tab(1).tip("0 = 투명");
    const SCALE: Slider = Slider::new("scale", "크기", 0.5, 2.0, 0.05, 1.25);
    const COLOR: Color = Color::new("color", "글자 색", 0x12AB_EF);
    const KEY: Key = Key::new("key", "키", 35);
    const MODE: Choice = Choice::new("mode", "방식", &[("a", "가"), ("b", "나")], "b").dropdown();
    const T: Table = Table::new(Category::Hud, Icon::Gauge).tabs(&["일반", "모양"]).items(&[SHOW.item(), SIZE.item(), ALPHA.item(), SCALE.item(), COLOR.item(), KEY.item(), MODE.item()]);
    const _: () = T.check();
    const LEN: usize = T.json_len();
    static JSON: [u8; LEN] = T.json::<LEN>();

    #[test]
    fn json_모양() {
        let s = core::str::from_utf8(&JSON).unwrap();
        assert_eq!(
            s,
            concat!(
                r##"{"category":"hud","icon":"gauge","tabs":["일반","모양"],"items":["##,
                r##"{"key":"show","name":"표시","type":"check","default":"1"},"##,
                r##"{"key":"size","name":"크기 \"큰\"","type":"choice","options":[["1","작게"],["2","보통"],["3","크게"]],"default":"2","tab":1},"##,
                r##"{"key":"alpha","name":"배경 투명도","type":"slider","min":0,"max":100,"step":5,"unit":"%","default":"60","tab":1,"tip":"0 = 투명"},"##,
                r##"{"key":"scale","name":"크기","type":"slider","min":0.5,"max":2,"step":0.05,"default":"1.25"},"##,
                r##"{"key":"color","name":"글자 색","type":"color","default":"#12abef"},"##,
                r##"{"key":"key","name":"키","type":"key","default":"35"},"##,
                r##"{"key":"mode","name":"방식","type":"dropdown","options":[["a","가"],["b","나"]],"default":"b"}]}"##
            )
        );
    }

    #[test]
    fn 숫자_글자() {
        let mut b = [0u8; 32];
        for (v, want) in [(0.0f32, "0"), (-1.5, "-1.5"), (0.001, "0.001"), (12.3456, "12.346"), (-0.0001, "0")] {
            let n = write_f32(v, &mut b, 0);
            assert_eq!(core::str::from_utf8(&b[..n]).unwrap(), want);
        }
        let n = write_i64(i64::MIN, &mut b, 0);
        assert_eq!(core::str::from_utf8(&b[..n]).unwrap(), "-9223372036854775808");
        assert_eq!(parse_hex("#ff0000"), Some(0xFF0000));
        assert_eq!(parse_hex("ff0000"), None);
    }

    #[test]
    fn 빈_표() {
        const P: Table = Table::plain();
        const L: usize = P.json_len();
        assert_eq!(&P.json::<L>(), br#"{"items":[]}"#);
    }
}
