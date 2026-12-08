//! ExtendVERSION 쓰기 도우미 (docs/lanes/extendversion.md). 月蝕은 1.7.10·1.8.9·1.12.2… 서버에 들어가는데,
//! 정품 HUD·인벤토리 배치(1.9+ 오프핸드 칸·공격 쿨다운·조합법 책 단추·HUD 물약 아이콘…)와 소리 이름(1.9 에서 전부 바뀜)이 버전마다 다르다.
//! 모드는 **1.8.9 기준으로** 쓰고, 배치·소리는 이 도우미로 물어본다 — 값은 공식 모드 ExtendVERSION 이 지금 접속 버전에 맞춰 준다.
//! 새 버전이 나오면 ExtendVERSION 만 새 판으로 바뀌고, 이걸 쓰는 모드는 다시 빌드하지 않아도 따라간다.
//!
//! 쓰는 법 (abi = 4, 매니페스트에 의존 선언):
//! ```ignore
//! struct M { ev: ev::Ev }
//! impl Mod for M {
//!     fn init() -> Self { subscribe(sub::HUD | sub::JOIN); M { ev: ev::Ev::new() } }
//!     fn event(&mut self, e: Event<'_>) -> bool { self.ev.event(&e); false }
//!     fn hud(&mut self, _p: f32, gw: u32, gh: u32) {
//!         if let Some(r) = self.ev.place("hotbar", ev::Side::Right, 40, 16, 2, gw, gh) { hud::rect(r.x as f32, …); }
//!     }
//! }
//! mc189_mod!(M, abi = 4, id = "my_mod", …, groups = ["base"], depends = ["extendversion@>=1.0"]);
//! ```
//! - 이 도우미는 ExtendVERSION 에 `table`·`sounds` 를 [`crate::modapi::call`] 로 물어 답을 기억한다 (처음 한 번 + 접속할 때마다).
//!   답이 오기 전(첫 틱 전)에는 [`Ev::ready`] 가 false 이고 배치·소리 함수가 `None` 을 준다.
//! - 그리기·소리 내기는 **이 모드가 직접** 한다 (`hud::*`·`ctl::sound`). ExtendVERSION 은 값만 준다 — 권한을 빌려 쓰는 길이 없다.
//! - 이득 기능은 여기에도 없다: 정품 화면·HUD 의 **겉모습 위치와 소리 이름**만 다룬다.
use crate::{modapi, Event};
use alloc::string::String;
use alloc::vec::Vec;

/// ExtendVERSION 모드 id
pub const MOD_ID: &str = "extendversion";
/// 배치·기능 표 (답: 줄 단위 글, [`Table::parse`])
pub const F_TABLE: &str = "table";
/// 소리 이름 표 (답: 줄 단위 글, [`Sounds::parse`])
pub const F_SOUNDS: &str = "sounds";
/// 표 형식 판 (`ev 1`)
pub const FORMAT: u32 = 1;

/// 화면 기준점 (GUI 배율 적용 뒤 크기 `gw`×`gh` 에서)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    TopLeft,
    TopCenter,
    TopRight,
    CenterLeft,
    Center,
    CenterRight,
    BottomLeft,
    BottomCenter,
    BottomRight,
}

impl Anchor {
    /// 표 글자 (`tl tc tr cl cc cr bl bc br`)
    pub fn parse(s: &str) -> Option<Anchor> {
        Some(match s {
            "tl" => Anchor::TopLeft,
            "tc" => Anchor::TopCenter,
            "tr" => Anchor::TopRight,
            "cl" => Anchor::CenterLeft,
            "cc" => Anchor::Center,
            "cr" => Anchor::CenterRight,
            "bl" => Anchor::BottomLeft,
            "bc" => Anchor::BottomCenter,
            "br" => Anchor::BottomRight,
            _ => return None,
        })
    }
    /// 기준점 좌표 — 정품처럼 정수 나눗셈 (`gw / 2`)
    pub fn origin(self, gw: u32, gh: u32) -> (i32, i32) {
        let (w, h) = (gw as i32, gh as i32);
        let x = match self {
            Anchor::TopLeft | Anchor::CenterLeft | Anchor::BottomLeft => 0,
            Anchor::TopCenter | Anchor::Center | Anchor::BottomCenter => w / 2,
            _ => w,
        };
        let y = match self {
            Anchor::TopLeft | Anchor::TopCenter | Anchor::TopRight => 0,
            Anchor::CenterLeft | Anchor::Center | Anchor::CenterRight => h / 2,
            _ => h,
        };
        (x, y)
    }
}

/// 화면 위 네모 (왼쪽 위 x,y · 폭 w · 높이 h). `w == 0` 은 가운데 맞춤 글처럼 폭이 글에 따라 바뀌는 요소 (x 가 가운데)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn overlaps(&self, o: &Rect) -> bool {
        self.w > 0 && self.h > 0 && o.w > 0 && o.h > 0 && self.x < o.x + o.w && o.x < self.x + self.w && self.y < o.y + o.h && o.y < self.y + self.h
    }
    pub fn contains(&self, px: i32, py: i32) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }
}

/// [`Ev::place`] 에서 어느 쪽에 붙일지
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    Above,
    Below,
}

/// 정품 요소 하나 (이름, 기준점, 기준점에서 x·y, 폭·높이)
#[derive(Clone, Debug, PartialEq)]
pub struct Elem {
    pub name: String,
    pub anchor: Anchor,
    pub dx: i32,
    pub dy: i32,
    pub w: i32,
    pub h: i32,
}

/// `table` 답: 버전·기능·정품 요소 배치·숫자
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    pub version: String,
    pub protocol: i32,
    /// 글자 서식 방식 (`legacy` = § 색 코드 0-9a-f·k-o·r)
    pub fmt: String,
    pub has: Vec<String>,
    pub elems: Vec<Elem>,
    pub nums: Vec<(String, i32)>,
}

impl Table {
    /// ```text
    /// ev 1
    /// ver 1.12.2 340
    /// fmt legacy
    /// has title action_bar offhand …
    /// r hotbar bc -91 -22 182 22
    /// n boss_bar_step 19
    /// ```
    /// 모르는 줄은 건너뛴다 (새 판 ExtendVERSION 이 줄을 더해도 옛 모드가 읽는다). 첫 줄 판이 다르면 None
    pub fn parse(s: &str) -> Option<Table> {
        let mut t = Table::default();
        let mut ok = false;
        for line in s.lines() {
            let mut it = line.split_whitespace();
            match it.next() {
                Some("ev") => ok = it.next().and_then(|v| v.parse::<u32>().ok()) == Some(FORMAT),
                Some("ver") => {
                    t.version = String::from(it.next().unwrap_or(""));
                    t.protocol = it.next().and_then(|v| v.parse().ok()).unwrap_or(0);
                }
                Some("fmt") => t.fmt = String::from(it.next().unwrap_or("legacy")),
                Some("has") => t.has.extend(it.map(String::from)),
                Some("r") => {
                    let name = it.next();
                    let anchor = it.next().and_then(Anchor::parse);
                    let n: Vec<i32> = it.filter_map(|v| v.parse().ok()).collect();
                    if let (Some(name), Some(anchor), [dx, dy, w, h]) = (name, anchor, n.as_slice()) {
                        t.elems.push(Elem { name: String::from(name), anchor, dx: *dx, dy: *dy, w: *w, h: *h });
                    }
                }
                Some("n") => {
                    if let (Some(k), Some(v)) = (it.next(), it.next().and_then(|v| v.parse().ok())) {
                        t.nums.push((String::from(k), v));
                    }
                }
                _ => {}
            }
        }
        ok.then_some(t)
    }

    pub fn has(&self, feature: &str) -> bool {
        self.has.iter().any(|h| h == feature)
    }

    pub fn num(&self, key: &str) -> Option<i32> {
        self.nums.iter().find(|(k, _)| k == key).map(|(_, v)| *v)
    }

    /// 정품 요소의 화면 위치 (이 버전에 없는 요소면 None)
    pub fn rect(&self, name: &str, gw: u32, gh: u32) -> Option<Rect> {
        let e = self.elems.iter().find(|e| e.name == name)?;
        let (ox, oy) = e.anchor.origin(gw, gh);
        Some(Rect { x: ox + e.dx, y: oy + e.dy, w: e.w, h: e.h })
    }

    /// 정품 요소 `near` 의 `side` 쪽에 `w`×`h` 를 붙이되, 그 버전의 다른 정품 요소와 겹치면 바깥으로 밀어낸다.
    /// 왼쪽·오른쪽은 세로 가운데, 위·아래는 왼쪽 끝을 맞춘다. `near` 가 없으면 None
    pub fn place(&self, near: &str, side: Side, w: i32, h: i32, gap: i32, gw: u32, gh: u32) -> Option<Rect> {
        let r = self.rect(near, gw, gh)?;
        let mut c = match side {
            Side::Right => Rect { x: r.x + r.w + gap, y: r.y + (r.h - h) / 2, w, h },
            Side::Left => Rect { x: r.x - gap - w, y: r.y + (r.h - h) / 2, w, h },
            Side::Above => Rect { x: r.x, y: r.y - gap - h, w, h },
            Side::Below => Rect { x: r.x, y: r.y + r.h + gap, w, h },
        };
        for _ in 0..16 {
            let hit = self.elems.iter().filter(|e| e.name != near).filter_map(|e| self.rect(&e.name, gw, gh)).find(|o| o.overlaps(&c));
            let Some(o) = hit else { break };
            match side {
                Side::Right => c.x = o.x + o.w + gap,
                Side::Left => c.x = o.x - gap - w,
                Side::Above => c.y = o.y - gap - h,
                Side::Below => c.y = o.y + o.h + gap,
            }
        }
        Some(c)
    }
}

/// `sounds` 답: 1.8.9 소리 이름 → 이 버전 이름
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sounds {
    /// true = 표에 없는 이름은 1.8.9 이름 그대로 (1.7.10·1.8.9). false = 표에 없으면 미확인 → 소리 안 냄
    pub same: bool,
    /// (1.8.9 이름, 이 버전 이름 — 빈 글 = 이 버전에 없는 소리)
    pub map: Vec<(String, String)>,
}

impl Sounds {
    /// ```text
    /// ev 1
    /// same 0
    /// random.orb entity.experience_orb.pickup
    /// mob.rabbit.hop -
    /// ```
    pub fn parse(s: &str) -> Option<Sounds> {
        let mut out = Sounds::default();
        let mut ok = false;
        for line in s.lines() {
            let mut it = line.split_whitespace();
            match (it.next(), it.next()) {
                (Some("ev"), v) => ok = v.and_then(|v| v.parse::<u32>().ok()) == Some(FORMAT),
                (Some("same"), v) => out.same = v == Some("1"),
                (Some(k), Some(v)) => out.map.push((String::from(k), String::from(if v == "-" { "" } else { v }))),
                _ => {}
            }
        }
        ok.then_some(out)
    }

    /// 1.8.9 소리 이름 → 이 버전 이름 (없는 소리·미확인이면 None)
    pub fn get<'a>(&'a self, name: &'a str) -> Option<&'a str> {
        match self.map.iter().find(|(k, _)| k == name) {
            Some((_, v)) if v.is_empty() => None,
            Some((_, v)) => Some(v.as_str()),
            None if self.same => Some(name),
            None => None,
        }
    }
}

/// ExtendVERSION 에 물어 둔 답을 들고 있는 도우미. 모드 구조체 필드로 하나 두고, `event` 를 모두 넘겨 준다
#[derive(Default)]
pub struct Ev {
    table: Option<Table>,
    sounds: Option<Sounds>,
    want_table: Option<u32>,
    want_sounds: Option<u32>,
    /// 마지막 답 코드 (ExtendVERSION 이 없거나 막혔을 때 진단용, [`modapi::OK`] 등)
    pub last_code: Option<u8>,
}

impl Ev {
    /// 만들면서 바로 물어본다 (`init` 에서). 답은 첫 틱 무렵 온다
    pub fn new() -> Ev {
        let mut e = Ev::default();
        e.request();
        e
    }

    /// 다시 묻기 (접속할 때 [`Ev::event`] 가 알아서 부른다)
    pub fn request(&mut self) {
        self.want_table = modapi::call(MOD_ID, F_TABLE, &[]);
        self.want_sounds = modapi::call(MOD_ID, F_SOUNDS, &[]);
    }

    /// 모드의 `event` 에서 모든 이벤트를 넘긴다. 접속(Join)이면 버전이 바뀌었을 수 있어 다시 묻고,
    /// 내 답이면 기억한다. 이 도우미가 쓴 이벤트면 true (Join 은 false — 모드도 쓰라고)
    pub fn event(&mut self, ev: &Event<'_>) -> bool {
        match *ev {
            Event::Join(_) | Event::Leave => {
                self.request();
                false
            }
            Event::ModReply { ticket, code, data } => {
                let text = core::str::from_utf8(data).unwrap_or("");
                if self.want_table == Some(ticket) {
                    self.want_table = None;
                    self.last_code = Some(code);
                    if code == modapi::OK {
                        self.table = Table::parse(text);
                    }
                    true
                } else if self.want_sounds == Some(ticket) {
                    self.want_sounds = None;
                    self.last_code = Some(code);
                    if code == modapi::OK {
                        self.sounds = Sounds::parse(text);
                    }
                    true
                } else {
                    false
                }
            }
            _ => false,
        }
    }

    /// 표를 받았는가
    pub fn ready(&self) -> bool {
        self.table.is_some()
    }

    pub fn table(&self) -> Option<&Table> {
        self.table.as_ref()
    }

    /// 접속 버전 이름 ("1.12.2"), 아직 모르면 ""
    pub fn version(&self) -> &str {
        self.table.as_ref().map_or("", |t| t.version.as_str())
    }

    /// 그 버전 정품에 그 기능이 있는가 (`title` · `action_bar` · `offhand` · `attack_cooldown` · `recipe_book` · `potion_hud` ·
    /// `boss_bar` · `boss_bar_multi` · `spectator` …, 목록은 docs/lanes/extendversion.md §3). 모르면 false
    pub fn has(&self, feature: &str) -> bool {
        self.table.as_ref().is_some_and(|t| t.has(feature))
    }

    /// 정품 요소 위치 (`hotbar` · `inventory` · `offhand` · `attack_indicator` · `boss_bar` · `title` …)
    pub fn rect(&self, name: &str, gw: u32, gh: u32) -> Option<Rect> {
        self.table.as_ref()?.rect(name, gw, gh)
    }

    /// 정품 요소 옆에 붙이기 (그 버전 정품 요소는 피한다) — [`Table::place`]
    pub fn place(&self, near: &str, side: Side, w: i32, h: i32, gap: i32, gw: u32, gh: u32) -> Option<Rect> {
        self.table.as_ref()?.place(near, side, w, h, gap, gw, gh)
    }

    /// 1.8.9 소리 이름 → 지금 버전 이름. 그 버전에 없거나 미확인이면 None
    pub fn sound<'a>(&'a self, name_189: &'a str) -> Option<&'a str> {
        self.sounds.as_ref()?.get(name_189)
    }

    /// 1.8.9 소리 이름으로 내게만 들리는 소리 (`ctl::sound`). 낸 이름을 돌려준다
    pub fn play(&self, name_189: &str, vol: f32, pitch: f32) -> Option<String> {
        let n = String::from(self.sound(name_189)?);
        crate::ctl::sound(&n, vol, pitch);
        Some(n)
    }

    /// 글자 서식 맞추기 — 지금 지원하는 버전(1.7.10~1.12.2)은 모두 같은 § 코드라 그대로 돌려준다
    /// (1.16+ 의 16진 색 같은 차이는 ExtendVERSION `fmt` 칸이 바뀌면 여기서 처리)
    pub fn text<'a>(&self, s: &'a str) -> &'a str {
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T189: &str = "ev 1\nver 1.8.9 47\nfmt legacy\nhas title action_bar boss_bar\nr hotbar bc -91 -22 182 22\nr inventory cc -88 -83 176 166\nn boss_bar_step 0\nzzz 새 줄\n";
    const T1122: &str = "ev 1\nver 1.12.2 340\nhas offhand attack_cooldown\nr hotbar bc -91 -22 182 22\nr offhand bc -120 -23 29 24\nr attack_indicator bc 97 -20 18 18\n";

    #[test]
    fn table_parse_and_rect() {
        let t = Table::parse(T189).unwrap();
        assert_eq!((t.version.as_str(), t.protocol), ("1.8.9", 47));
        assert!(t.has("title") && !t.has("offhand"));
        assert_eq!(t.rect("hotbar", 427, 240), Some(Rect { x: 213 - 91, y: 218, w: 182, h: 22 }));
        assert_eq!(t.rect("inventory", 427, 240), Some(Rect { x: 213 - 88, y: 120 - 83, w: 176, h: 166 }));
        assert_eq!(t.rect("offhand", 427, 240), None);
        assert!(Table::parse("ev 2\nver x 1").is_none(), "판이 다르면 안 읽는다");
    }

    #[test]
    fn place_avoids_vanilla_elements() {
        let a = Table::parse(T189).unwrap();
        let b = Table::parse(T1122).unwrap();
        // 1.8.9: 핫바 오른쪽 바로 옆
        assert_eq!(a.place("hotbar", Side::Right, 20, 16, 2, 427, 240), Some(Rect { x: 213 + 91 + 2, y: 218 + 3, w: 20, h: 16 }));
        // 1.12.2: 공격 쿨다운 표시(97..115)를 피해 그 바깥
        assert_eq!(b.place("hotbar", Side::Right, 20, 16, 2, 427, 240), Some(Rect { x: 213 + 97 + 18 + 2, y: 218 + 3, w: 20, h: 16 }));
        // 왼쪽: 오프핸드 칸(-120..-91)을 피한다
        assert_eq!(b.place("hotbar", Side::Left, 20, 16, 2, 427, 240).unwrap().x, 213 - 120 - 2 - 20);
        assert!(b.place("없는것", Side::Left, 1, 1, 0, 10, 10).is_none());
    }

    #[test]
    fn sounds_same_and_mapped() {
        let s = Sounds::parse("ev 1\nsame 1\nmob.rabbit.hop -\n").unwrap();
        assert_eq!(s.get("random.orb"), Some("random.orb"));
        assert_eq!(s.get("mob.rabbit.hop"), None, "1.7.10 에 없는 소리");
        let s = Sounds::parse("ev 1\nsame 0\nrandom.orb entity.experience_orb.pickup\n").unwrap();
        assert_eq!(s.get("random.orb"), Some("entity.experience_orb.pickup"));
        assert_eq!(s.get("random.wood_click"), None, "미확인은 안 낸다");
    }
}
