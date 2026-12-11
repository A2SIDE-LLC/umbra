//! ---- animlib ---- 엔진 애니메이션 라이브러리의 **클라·isrv 공용(순수) 부분** — docs/lanes/animlib.md.
//!
//! - 클립 형식 [`Clip`]: Bedrock `.animation.json`(GeckoLib 판 포함 — `easing`) + Emotecraft 식 관절(`bend`·`axis`),
//!   Blockbench `.bbmodel` 의 `animations`. 키프레임 사건(`timeline`·`sound_effects`·`particle_effects`, bbmodel effects 애니메이터)도 읽는다.
//! - 값 공간: 읽을 때 **정품 모델 공간**으로 바꿔 둔다 (y 아래·앞 −z, ModelRenderer.rotateAngle 과 같은 부호).
//!   Bedrock/Blockbench 키 회전 (도) → 라디안 그대로 (부호 같음), 위치 픽셀 (x, y, z) → (x, −y, z), 배율 그대로,
//!   굽힘·축 (도, Emotecraft/月蝕 이모트 규약) → 라디안. 근거: Blockbench 자바 모델 공간 = 정품 공간을 z 둘레 180° 돌린 것이라
//!   Blockbench 화면 회전 = 쉬는 회전 + (−x, −y, z) 키가 정품에서는 (+x, +y, +z) 로 더해진다 (§2 문서).
//! - 섞기·재생 상태 없음 (클라 `src/animlib`, 서버 [`srv`] 가 든다). 여기서는 클립 표본·사건 시각·서버→클라 패킷·자원 묶음 읽기만.
//!
//! 전부 **보이는 것만** 바꾸는 데 쓰인다. 판정·이동·히트박스와 무관하다 (서버 쪽 사건은 「시각 알림」뿐).

#[cfg(feature = "mods")]
pub mod srv;
#[cfg(test)]
mod tests;

use serde_json::Value;

/// 서버 → 클라 S3F 채널
pub const CH_ANIM: &str = "gesshoku:anim";
/// 클립 파일 하나 최대 크기
pub const MAX_FILE: usize = 4 << 20;
/// 파일 하나의 클립 최대 수
pub const MAX_CLIPS: usize = 128;
/// 클립 하나의 뼈 트랙 최대 수
pub const MAX_BONES: usize = 64;
/// 클립 하나의 키 합계 최대
pub const MAX_KEYS: usize = 65536;
/// 클립 하나의 사건 최대 수
pub const MAX_EVENTS: usize = 256;
/// 클립 이름 최대 바이트 (`모드id:이름` 전체)
pub const MAX_NAME: usize = 96;
/// 엔티티 하나의 층 최대 수 (모드·서버 합)
pub const MAX_LAYERS: usize = 8;
/// 층 칸 번호 범위 (모드마다·서버마다 따로 쓴다)
pub const MAX_SLOT: u8 = 15;
/// 굽힘 최대 (라디안, 150°) — emjoint 규약과 같다
pub const MAX_BEND: f32 = 150.0 * core::f32::consts::PI / 180.0;

/// 재생 깃발 (play flags). 클라 `mc_anim.play`·서버 `mc_srv_anim.play`·패킷이 같은 비트를 쓴다
pub mod flag {
    /// 더하기: 정품·생동감 자세 위에 더한다 (없으면 덮기 — 움직이는 뼈는 클립 값으로 바꾼다)
    pub const ADDITIVE: u32 = 1 << 0;
    /// 좌우 반전 (right_* ↔ left_*, y·z 회전과 x 위치 뒤집기)
    pub const MIRROR: u32 = 1 << 1;
    /// 1인칭에서도 보인다: 내 플레이어의 팔(소매·든 것 포함)을 몸 자리에 그리고 정품 1인칭 손을 숨긴다
    pub const FIRST_PERSON: u32 = 1 << 2;
    /// 생동감 애니메이션(liveanim)을 이 층 가중치만큼 물린다 (덮는 뼈만이 아니라 몸 전체)
    pub const NO_LIVE: u32 = 1 << 3;
    /// 반복 클립의 시작 위상을 전역 시계에 맞춘다 (여러 엔티티가 박자를 맞춰 춤추게). start 는 그 위에 더한다
    pub const SYNC: u32 = 1 << 4;
    /// 같은 칸에서 같은 클립이 이미 돌면 처음부터 다시 (없으면 그대로 둔다)
    pub const RESTART: u32 = 1 << 5;
    /// 클립의 loop 를 무시하고 반복
    pub const LOOP: u32 = 1 << 6;
    /// 클립의 loop 를 무시하고 끝 자세로 멈춤 (stop 까지)
    pub const HOLD: u32 = 1 << 7;
    /// 아는 비트 전부
    pub const ALL: u32 = (1 << 8) - 1;
}

/// 구간 보간
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interp {
    Linear,
    /// Blockbench catmullrom (앞뒤 키를 본다)
    CatmullRom,
    Step,
}

/// GeckoLib 의 easing (구간 **끝** 키에 붙는다 — GeckoLib 규약). 선형 보간 비율 f 를 바꾼다
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ease {
    In(Curve),
    Out(Curve),
    InOut(Curve),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Curve {
    Sine,
    Quad,
    Cubic,
    Quart,
    Quint,
    Expo,
    Circ,
    Back,
    Elastic,
    Bounce,
}

fn curve_in(c: Curve, t: f32) -> f32 {
    use core::f32::consts::PI;
    match c {
        Curve::Sine => 1.0 - (t * PI / 2.0).cos(),
        Curve::Quad => t * t,
        Curve::Cubic => t * t * t,
        Curve::Quart => t * t * t * t,
        Curve::Quint => t * t * t * t * t,
        Curve::Expo => {
            if t <= 0.0 {
                0.0
            } else {
                2f32.powf(10.0 * t - 10.0)
            }
        }
        Curve::Circ => 1.0 - (1.0 - t * t).max(0.0).sqrt(),
        Curve::Back => {
            let c1 = 1.70158;
            (c1 + 1.0) * t * t * t - c1 * t * t
        }
        Curve::Elastic => {
            if t <= 0.0 || t >= 1.0 {
                t.clamp(0.0, 1.0)
            } else {
                -(2f32.powf(10.0 * t - 10.0)) * ((t * 10.0 - 10.75) * (2.0 * PI / 3.0)).sin()
            }
        }
        Curve::Bounce => 1.0 - bounce_out(1.0 - t),
    }
}

fn bounce_out(t: f32) -> f32 {
    let (n1, d1) = (7.5625, 2.75);
    if t < 1.0 / d1 {
        n1 * t * t
    } else if t < 2.0 / d1 {
        let t = t - 1.5 / d1;
        n1 * t * t + 0.75
    } else if t < 2.5 / d1 {
        let t = t - 2.25 / d1;
        n1 * t * t + 0.9375
    } else {
        let t = t - 2.625 / d1;
        n1 * t * t + 0.984375
    }
}

impl Ease {
    pub fn apply(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Ease::In(c) => curve_in(c, t),
            Ease::Out(c) => 1.0 - curve_in(c, 1.0 - t),
            Ease::InOut(c) => {
                if t < 0.5 {
                    curve_in(c, t * 2.0) * 0.5
                } else {
                    1.0 - curve_in(c, (1.0 - t) * 2.0) * 0.5
                }
            }
        }
    }

    /// GeckoLib EasingType 이름 (`easeInOutSine` …). 모르면 None (= 선형)
    pub fn parse(s: &str) -> Option<Ease> {
        let (kind, rest) = if let Some(r) = s.strip_prefix("easeInOut") {
            (2, r)
        } else if let Some(r) = s.strip_prefix("easeIn") {
            (0, r)
        } else if let Some(r) = s.strip_prefix("easeOut") {
            (1, r)
        } else {
            return None;
        };
        let c = match rest {
            "Sine" => Curve::Sine,
            "Quad" => Curve::Quad,
            "Cubic" => Curve::Cubic,
            "Quart" => Curve::Quart,
            "Quint" => Curve::Quint,
            "Expo" => Curve::Expo,
            "Circ" => Curve::Circ,
            "Back" => Curve::Back,
            "Elastic" => Curve::Elastic,
            "Bounce" => Curve::Bounce,
            _ => return None,
        };
        Some(match kind {
            0 => Ease::In(c),
            1 => Ease::Out(c),
            _ => Ease::InOut(c),
        })
    }
}

/// 키 하나. 그 시각에 `pre` 에서 `post` 로 건너뛴다 (Bedrock pre/post — 보통 둘이 같다)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Key {
    pub t: f32,
    pub pre: [f32; 3],
    pub post: [f32; 3],
    /// 이 키에서 **시작하는** 구간의 보간 (Bedrock lerp_mode · bbmodel interpolation)
    pub interp: Interp,
    /// 이 키에서 **끝나는** 구간의 easing (GeckoLib)
    pub ease: Option<Ease>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Track {
    /// 시간 오름차순 (같은 시간은 하나)
    pub keys: Vec<Key>,
}

fn lerp3(a: [f32; 3], b: [f32; 3], f: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f, a[2] + (b[2] - a[2]) * f]
}

fn catmull(p0: f32, p1: f32, p2: f32, p3: f32, t: f32) -> f32 {
    let (t2, t3) = (t * t, t * t * t);
    0.5 * ((2.0 * p1) + (p2 - p0) * t + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2 + (3.0 * p1 - p0 - 3.0 * p2 + p3) * t3)
}

impl Track {
    pub fn end(&self) -> f32 {
        self.keys.last().map_or(0.0, |k| k.t)
    }

    /// 시각 t (초, 클립 안 시간) 의 값
    pub fn sample(&self, t: f32) -> [f32; 3] {
        let k = &self.keys;
        let n = k.len();
        if n == 0 {
            return [0.0; 3];
        }
        if n == 1 || t <= k[0].t {
            return if t < k[0].t { k[0].pre } else { k[0].post };
        }
        if t >= k[n - 1].t {
            return k[n - 1].post;
        }
        let i = k.partition_point(|x| x.t <= t) - 1;
        let (a, b) = (&k[i], &k[i + 1]);
        let dt = b.t - a.t;
        let f = if dt > 0.0 { ((t - a.t) / dt).clamp(0.0, 1.0) } else { 0.0 };
        // Blockbench: 앞 키가 catmullrom 이거나 (앞이 linear 이고 뒤가 catmullrom) 이면 catmullrom
        let mode = if a.interp == Interp::CatmullRom || (a.interp == Interp::Linear && b.interp == Interp::CatmullRom) { Interp::CatmullRom } else { a.interp };
        match mode {
            Interp::Step => a.post,
            Interp::CatmullRom => {
                let p0 = if i > 0 { k[i - 1].post } else { a.post };
                let p3 = if i + 2 < n { k[i + 2].pre } else { b.pre };
                let mut o = [0.0; 3];
                for c in 0..3 {
                    o[c] = catmull(p0[c], a.post[c], b.pre[c], p3[c], f);
                }
                o
            }
            Interp::Linear => {
                let f = match b.ease {
                    Some(e) => e.apply(f),
                    None => f,
                };
                lerp3(a.post, b.pre, f)
            }
        }
    }
}

/// 뼈 하나의 트랙들 (값은 정품 모델 공간 — 모듈 설명)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BoneTrack {
    /// 맞춘 뼈 이름 ([`canon`] 을 지난 이름, 예 `right_arm`)
    pub name: String,
    /// 회전 (라디안, rotateAngle 부호)
    pub rot: Option<Track>,
    /// 위치 (픽셀, 정품 공간 — 회전점에 더한다)
    pub pos: Option<Track>,
    /// 배율 (곱)
    pub scale: Option<Track>,
    /// 굽힘 (라디안, x 성분만)
    pub bend: Option<Track>,
    /// 굽힘 축 (라디안, x 성분만)
    pub axis: Option<Track>,
}

/// 끝난 뒤
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoopMode {
    /// 끝나면 내려간다 (fade_out)
    Once,
    Loop,
    /// 끝 자세로 멈춘다 (stop 까지)
    Hold,
}

/// 키프레임 사건 종류
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EvKind {
    /// Bedrock `timeline` · bbmodel timeline (글 그대로)
    Timeline = 0,
    /// `sound_effects` (effect 이름 — 엔진이 모드 묶음의 같은 이름 .ogg 를 그 엔티티 자리에서 낸다)
    Sound = 1,
    /// `particle_effects` (effect 이름 · locator)
    Particle = 2,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub t: f32,
    pub kind: EvKind,
    pub name: String,
    /// particle locator (없으면 빈 글)
    pub locator: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    /// 파일 안 이름 (Bedrock 의 `animation.x.y` 키 · bbmodel name)
    pub name: String,
    /// 초 (0 = 한 자세)
    pub length: f32,
    pub mode: LoopMode,
    pub bones: Vec<BoneTrack>,
    /// 시간 순
    pub events: Vec<Event>,
    /// 굽힘 트랙이 하나라도 있나 (그리기 길 고르기 — 없으면 GPU 상주 모양 그대로)
    pub has_bend: bool,
}

impl Clip {
    /// 재생 시간 → 클립 안 시간 (mode 는 깃발로 바꿀 수 있어 따로 받는다)
    pub fn local_time(&self, t: f32, mode: LoopMode) -> f32 {
        if !t.is_finite() || self.length <= 0.0 {
            return 0.0;
        }
        match mode {
            LoopMode::Loop => t.rem_euclid(self.length),
            LoopMode::Once | LoopMode::Hold => t.clamp(0.0, self.length),
        }
    }

    pub fn bone(&self, name: &str) -> Option<&BoneTrack> {
        self.bones.iter().find(|b| b.name == name)
    }

    /// 재생 시간 (t0, t1] 사이에 지나간 사건 (반복이면 고리를 돈다). t0 < 0 이면 0 초 사건도 포함. 순서대로 f 를 부른다 (사건, 그 사건의 재생 시간)
    pub fn events_between(&self, t0: f32, t1: f32, mode: LoopMode, mut f: impl FnMut(&Event, f32)) {
        if self.events.is_empty() || !(t1 > t0) || !t0.is_finite() || !t1.is_finite() {
            return;
        }
        let len = self.length;
        if mode != LoopMode::Loop || len <= 0.0 {
            for e in &self.events {
                let et = e.t;
                if (et > t0 || (t0 < 0.0 && et >= 0.0 && et > t0)) && et <= t1 {
                    f(e, et);
                }
            }
            return;
        }
        // 반복: 고리마다 (한 프레임에 너무 많이 돌면 4 바퀴까지만)
        let start_lap = (t0.max(0.0) / len).floor() as i64;
        let end_lap = (t1 / len).floor() as i64;
        let first = if t0 < 0.0 { 0 } else { start_lap };
        for lap in first.max(end_lap - 3)..=end_lap {
            let base = lap as f32 * len;
            for e in &self.events {
                // 끝 시각(= 길이) 사건은 다음 바퀴 0 과 같다 — 한 번만
                if e.t >= len && len > 0.0 {
                    continue;
                }
                let et = base + e.t;
                if et > t0 && et <= t1 {
                    f(e, et);
                }
            }
        }
    }

    pub fn check(&self) -> Result<(), String> {
        if !self.length.is_finite() || self.length < 0.0 || self.length > 3600.0 {
            return Err(format!("클립 `{}` 길이가 틀렸다", self.name));
        }
        if self.bones.len() > MAX_BONES {
            return Err(format!("클립 `{}` 뼈 {}개 — 최대 {MAX_BONES}", self.name, self.bones.len()));
        }
        if self.events.len() > MAX_EVENTS {
            return Err(format!("클립 `{}` 사건 {}개 — 최대 {MAX_EVENTS}", self.name, self.events.len()));
        }
        let mut keys = 0;
        for b in &self.bones {
            for t in [&b.rot, &b.pos, &b.scale, &b.bend, &b.axis].into_iter().flatten() {
                keys += t.keys.len();
                if t.keys.iter().any(|k| !k.t.is_finite() || k.t < 0.0 || k.pre.iter().chain(&k.post).any(|v| !v.is_finite())) || t.keys.windows(2).any(|w| w[1].t <= w[0].t) {
                    return Err(format!("클립 `{}` 뼈 `{}`: 키 시간은 0 이상 오름차순·값은 유한", self.name, b.name));
                }
            }
        }
        if keys > MAX_KEYS {
            return Err(format!("클립 `{}` 키 {keys}개 — 최대 {MAX_KEYS}", self.name));
        }
        Ok(())
    }
}

/// 읽기 선택 (모드가 JSON 으로 준다 — 모두 없어도 된다)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LoadOpts {
    /// 뼈 이름 바꾸기 (파일 이름 → 엔진 이름). [`canon`] 보다 먼저
    pub map: Vec<(String, String)>,
    /// 위치 y 를 뒤집지 않는다 (月蝕 이모트 emotes.json 처럼 정품 부호로 쓴 파일)
    pub vanilla_pos: bool,
    /// PlayerAnimator/Emotecraft 이름 규약: `body` = 몸 전체(root), `torso` = 몸통
    pub player_animator: bool,
}

impl LoadOpts {
    /// `{"map":{"파일이름":"엔진이름"},"space":"vanilla","names":"playeranimator"}`
    pub fn parse(s: &[u8]) -> Result<LoadOpts, String> {
        if s.iter().all(|b| b.is_ascii_whitespace()) {
            return Ok(LoadOpts::default());
        }
        let v: Value = serde_json::from_slice(s).map_err(|e| format!("읽기 선택 JSON 오류: {e}"))?;
        let mut o = LoadOpts::default();
        if let Some(m) = v.get("map").and_then(|m| m.as_object()) {
            for (k, x) in m.iter().take(64) {
                o.map.push((k.clone(), x.as_str().ok_or("map 값은 글이어야 한다")?.to_string()));
            }
        }
        o.vanilla_pos = v.get("space").and_then(|x| x.as_str()) == Some("vanilla");
        o.player_animator = v.get("names").and_then(|x| x.as_str()) == Some("playeranimator");
        Ok(o)
    }
}

/// 뼈 이름 맞추기: 흔한 이름들(Bedrock geometry.humanoid · Blockbench · PlayerAnimator · 자바 필드 이름 · 1.17 Mojang 이름)을
/// 엔진 이름(소문자 `snake_case`)으로. 모르는 이름은 소문자·`snake_case` 로만 바꿔 둔다 (몹 뼈 표가 그 이름으로 찾는다)
pub fn canon(name: &str, pa: bool) -> String {
    // camelCase → snake_case, 소문자
    let mut s = String::with_capacity(name.len() + 4);
    let mut prev_lower = false;
    for ch in name.chars() {
        if ch.is_ascii_uppercase() {
            if prev_lower {
                s.push('_');
            }
            s.push(ch.to_ascii_lowercase());
            prev_lower = false;
        } else {
            s.push(if ch == '-' || ch == ' ' || ch == '.' { '_' } else { ch });
            prev_lower = ch.is_ascii_lowercase() || ch.is_ascii_digit();
        }
    }
    let s = s.strip_prefix("biped_").map(str::to_string).unwrap_or(s);
    let fixed = match s.as_str() {
        // PlayerAnimator 이름: body = 몸 전체, torso = 윗몸
        "body" if pa => "root",
        "torso" | "upper_body" | "chest" => "body",
        "arm_right" | "rightarm" | "r_arm" => "right_arm",
        "arm_left" | "leftarm" | "l_arm" => "left_arm",
        "leg_right" | "rightleg" | "r_leg" => "right_leg",
        "leg_left" | "leftleg" | "l_leg" => "left_leg",
        "hat" | "headwear" => "head",
        "whole_body" | "whole" | "all" => "root",
        _ => return s,
    };
    fixed.to_string()
}

fn num(v: &Value) -> Option<f32> {
    match v {
        Value::Number(n) => n.as_f64().map(|x| x as f32).filter(|x| x.is_finite()),
        Value::String(s) => s.trim().parse::<f32>().ok().filter(|x| x.is_finite()),
        _ => None,
    }
}

/// 값: [x,y,z] · 숫자 하나 (세 성분 같음) · 숫자 글. Molang 식은 None
fn vec_of(v: &Value) -> Option<[f32; 3]> {
    match v {
        Value::Array(a) if a.len() >= 3 => Some([num(&a[0])?, num(&a[1])?, num(&a[2])?]),
        Value::Array(a) if a.len() == 1 => num(&a[0]).map(|x| [x; 3]),
        _ => num(v).map(|x| [x; 3]),
    }
}

/// 채널 종류
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ch {
    Rot,
    Pos,
    Scale,
    Bend,
    Axis,
}

fn conv(ch: Ch, v: [f32; 3], o: &LoadOpts) -> [f32; 3] {
    match ch {
        Ch::Rot => v.map(f32::to_radians),
        Ch::Pos if o.vanilla_pos => v,
        Ch::Pos => [v[0], -v[1], v[2]],
        Ch::Scale => v,
        Ch::Bend | Ch::Axis => [v[0].to_radians(), 0.0, 0.0],
    }
}

fn interp_of(s: &str) -> Interp {
    match s {
        "step" => Interp::Step,
        "catmullrom" | "smooth" => Interp::CatmullRom,
        _ => Interp::Linear,
    }
}

/// (시간, pre, post, 보간, easing) 목록 → 트랙 (시간 순, 같은 시간은 나중 것)
fn track(mut keys: Vec<Key>) -> Option<Track> {
    if keys.is_empty() {
        return None;
    }
    keys.sort_by(|a, b| a.t.total_cmp(&b.t));
    let mut out: Vec<Key> = Vec::with_capacity(keys.len());
    for k in keys {
        match out.last_mut() {
            Some(l) if l.t == k.t => *l = k,
            _ => out.push(k),
        }
    }
    Some(Track { keys: out })
}

struct Counter {
    molang: usize,
}

/// Bedrock 채널 하나 (상수 · {"시간": 값 | {pre, post, lerp_mode, easing}})
fn bed_keys(v: &Value, ch: Ch, o: &LoadOpts, cnt: &mut Counter) -> Vec<Key> {
    let mut out = Vec::new();
    let mut one = |t: f32, k: &Value| {
        let (pre, post, interp, ease) = match k {
            Value::Object(m) if m.contains_key("post") || m.contains_key("pre") || m.contains_key("vector") => {
                let post = m.get("post").or_else(|| m.get("vector")).or_else(|| m.get("pre")).and_then(vec_of);
                let pre = m.get("pre").and_then(vec_of).or(post);
                let ease = m.get("easing").and_then(|e| e.as_str()).and_then(Ease::parse);
                let mut ip = interp_of(m.get("lerp_mode").and_then(|x| x.as_str()).unwrap_or("linear"));
                if m.get("easing").and_then(|e| e.as_str()) == Some("step") {
                    ip = Interp::Step;
                }
                (pre, post, ip, ease)
            }
            _ => {
                let x = vec_of(k);
                (x, x, Interp::Linear, None)
            }
        };
        match (pre, post) {
            (Some(a), Some(b)) => out.push(Key { t, pre: conv(ch, a, o), post: conv(ch, b, o), interp, ease }),
            _ => cnt.molang += 1,
        }
    };
    match v {
        Value::Object(m) if !m.contains_key("post") && !m.contains_key("pre") && !m.contains_key("vector") => {
            for (ts, k) in m {
                let Ok(t) = ts.trim().parse::<f32>() else { continue };
                if t.is_finite() && t >= 0.0 {
                    one(t, k);
                }
            }
        }
        _ => one(0.0, v),
    }
    out
}

fn bone_name(raw: &str, o: &LoadOpts) -> String {
    let n = o.map.iter().find(|(a, _)| a == raw).map(|(_, b)| b.as_str()).unwrap_or(raw);
    canon(n, o.player_animator)
}

fn loop_of(v: &Value) -> LoopMode {
    match v {
        Value::Bool(true) => LoopMode::Loop,
        Value::String(s) if s == "loop" || s == "true" => LoopMode::Loop,
        Value::String(s) if s == "hold" || s == "hold_on_last_frame" => LoopMode::Hold,
        _ => LoopMode::Once,
    }
}

fn finish(mut c: Clip) -> Result<Clip, String> {
    c.events.sort_by(|a, b| a.t.total_cmp(&b.t));
    c.has_bend = c.bones.iter().any(|b| b.bend.is_some());
    c.check()?;
    Ok(c)
}

/// Bedrock/GeckoLib 사건 칸 (`"시간": {"effect": …}` 또는 그 배열, timeline 은 글·글 배열)
fn bed_events(a: &Value, out: &mut Vec<Event>) {
    for (key, kind) in [("timeline", EvKind::Timeline), ("sound_effects", EvKind::Sound), ("particle_effects", EvKind::Particle)] {
        for (ts, v) in a[key].as_object().into_iter().flatten() {
            let Ok(t) = ts.trim().parse::<f32>() else { continue };
            if !t.is_finite() || t < 0.0 {
                continue;
            }
            let items: Vec<&Value> = match v {
                Value::Array(x) => x.iter().collect(),
                x => vec![x],
            };
            for it in items {
                let (name, loc) = match it {
                    Value::String(s) => (s.clone(), String::new()),
                    Value::Object(m) => (
                        m.get("effect").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                        m.get("locator").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                    ),
                    _ => continue,
                };
                if !name.is_empty() && out.len() < MAX_EVENTS {
                    out.push(Event { t, kind, name: name.chars().take(64).collect(), locator: loc.chars().take(32).collect() });
                }
            }
        }
    }
}

/// Bedrock `.animation.json` (GeckoLib 포함): `{"animations": {이름: {loop, animation_length, bones, timeline, sound_effects, particle_effects}}}`
pub fn parse_bedrock(v: &Value, o: &LoadOpts) -> Result<Vec<Clip>, String> {
    let anims = v["animations"].as_object().ok_or("animations 가 없다 (Bedrock animation.json 이 아니다)")?;
    let mut clips = Vec::new();
    let mut cnt = Counter { molang: 0 };
    for (name, a) in anims {
        if clips.len() >= MAX_CLIPS {
            return Err(format!("애니메이션이 {MAX_CLIPS}개를 넘는다"));
        }
        let mut bones: Vec<BoneTrack> = Vec::new();
        let mut end = 0.0f32;
        for (bn, b) in a["bones"].as_object().into_iter().flatten() {
            let nm = bone_name(bn, o);
            let mut bt = BoneTrack { name: nm.clone(), ..Default::default() };
            for (key, ch) in [("rotation", Ch::Rot), ("position", Ch::Pos), ("scale", Ch::Scale), ("bend", Ch::Bend), ("axis", Ch::Axis)] {
                let Some(x) = b.get(key) else { continue };
                let t = track(bed_keys(x, ch, o, &mut cnt));
                end = end.max(t.as_ref().map_or(0.0, Track::end));
                match ch {
                    Ch::Rot => bt.rot = t,
                    Ch::Pos => bt.pos = t,
                    Ch::Scale => bt.scale = t,
                    Ch::Bend => bt.bend = t,
                    Ch::Axis => bt.axis = t,
                }
            }
            if bt.bend.as_ref().is_some_and(|t| t.keys.iter().any(|k| k.pre[0].abs() > MAX_BEND || k.post[0].abs() > MAX_BEND)) {
                return Err(format!("`{name}` 뼈 `{bn}` 굽힘이 150° 를 넘는다"));
            }
            if bt.rot.is_none() && bt.pos.is_none() && bt.scale.is_none() && bt.bend.is_none() && bt.axis.is_none() {
                continue;
            }
            // 같은 이름으로 맞춰진 뼈가 둘이면 (hat 과 head 등) 앞 것을 둔다
            if !bones.iter().any(|x| x.name == nm) {
                bones.push(bt);
            }
        }
        let mut events = Vec::new();
        bed_events(a, &mut events);
        end = events.iter().fold(end, |m, e| m.max(e.t));
        let length = num(&a["animation_length"]).filter(|&l| l > 0.0).unwrap_or(end);
        clips.push(finish(Clip { name: name.clone(), length, mode: loop_of(&a["loop"]), bones, events, has_bend: false })?);
    }
    if cnt.molang > 0 {
        eprintln!("[animlib] Molang 식 키 {}개는 건너뛴다 (숫자만 받는다)", cnt.molang);
    }
    Ok(clips)
}

/// Blockbench `.bbmodel` 의 `animations` (뼈 애니메이터는 이름으로, effects 애니메이터는 사건으로)
pub fn parse_bbmodel(v: &Value, o: &LoadOpts) -> Result<Vec<Clip>, String> {
    let list = v["animations"].as_array().ok_or("animations 가 없다 (bbmodel 이 아니다)")?;
    // 새 판 bbmodel: outliner 엔 uuid 만 — 이름은 groups 에서
    let mut names: Vec<(String, String)> = Vec::new();
    for g in v["groups"].as_array().into_iter().flatten() {
        if let (Some(u), Some(n)) = (g["uuid"].as_str(), g["name"].as_str()) {
            names.push((u.to_string(), n.to_string()));
        }
    }
    let mut clips = Vec::new();
    let mut cnt = Counter { molang: 0 };
    for a in list {
        if clips.len() >= MAX_CLIPS {
            return Err(format!("애니메이션이 {MAX_CLIPS}개를 넘는다"));
        }
        let name = a["name"].as_str().unwrap_or("anim").to_string();
        let mut bones: Vec<BoneTrack> = Vec::new();
        let mut events = Vec::new();
        let mut end = 0.0f32;
        for (uuid, an) in a["animators"].as_object().into_iter().flatten() {
            let ty = an["type"].as_str().unwrap_or("bone");
            if ty == "effect" {
                for k in an["keyframes"].as_array().into_iter().flatten() {
                    let t = num(&k["time"]).unwrap_or(0.0).max(0.0);
                    let dp = &k["data_points"][0];
                    let (kind, nm) = match k["channel"].as_str() {
                        Some("sound") => (EvKind::Sound, dp["effect"].as_str().or(dp["file"].as_str())),
                        Some("particle") => (EvKind::Particle, dp["effect"].as_str().or(dp["file"].as_str())),
                        Some("timeline") => (EvKind::Timeline, dp["script"].as_str()),
                        _ => continue,
                    };
                    if let Some(nm) = nm.filter(|s| !s.is_empty()) {
                        if events.len() < MAX_EVENTS {
                            events.push(Event { t, kind, name: nm.chars().take(64).collect(), locator: dp["locator"].as_str().unwrap_or("").chars().take(32).collect() });
                        }
                    }
                }
                continue;
            }
            if ty != "bone" {
                continue;
            }
            let raw = an["name"].as_str().map(str::to_string).or_else(|| names.iter().find(|(u, _)| u == uuid).map(|(_, n)| n.clone()));
            let Some(raw) = raw else { continue };
            let nm = bone_name(&raw, o);
            let mut keys: [Vec<Key>; 3] = Default::default();
            for k in an["keyframes"].as_array().into_iter().flatten() {
                let (slot, ch) = match k["channel"].as_str() {
                    Some("rotation") => (0, Ch::Rot),
                    Some("position") => (1, Ch::Pos),
                    Some("scale") => (2, Ch::Scale),
                    _ => continue,
                };
                let t = num(&k["time"]).unwrap_or(0.0).max(0.0);
                let pts = k["data_points"].as_array();
                let read = |dp: &Value| -> Option<[f32; 3]> { Some([num(&dp["x"])?, num(&dp["y"])?, num(&dp["z"])?]) };
                let pre = pts.and_then(|p| p.first()).and_then(read);
                // 두 점이면 [pre, post] (Blockbench "Separate" 키)
                let post = pts.and_then(|p| p.get(1)).and_then(read).or(pre);
                let (Some(pre), Some(post)) = (pre, post) else {
                    cnt.molang += 1;
                    continue;
                };
                end = end.max(t);
                keys[slot].push(Key { t, pre: conv(ch, pre, o), post: conv(ch, post, o), interp: interp_of(k["interpolation"].as_str().unwrap_or("linear")), ease: None });
            }
            let [r, p, s] = keys;
            let bt = BoneTrack { name: nm.clone(), rot: track(r), pos: track(p), scale: track(s), bend: None, axis: None };
            if (bt.rot.is_some() || bt.pos.is_some() || bt.scale.is_some()) && !bones.iter().any(|x| x.name == nm) {
                bones.push(bt);
            }
        }
        end = events.iter().fold(end, |m, e| m.max(e.t));
        let length = num(&a["length"]).filter(|&l| l > 0.0).unwrap_or(end);
        clips.push(finish(Clip { name, length, mode: loop_of(&a["loop"]), bones, events, has_bend: false })?);
    }
    if cnt.molang > 0 {
        eprintln!("[animlib] bbmodel Molang 식 키 {}개는 건너뛴다", cnt.molang);
    }
    Ok(clips)
}

/// 파일 하나 → 클립들. JSON 에 `animations` 객체면 Bedrock/GeckoLib, 배열이면 bbmodel
pub fn parse(bytes: &[u8], o: &LoadOpts) -> Result<Vec<Clip>, String> {
    if bytes.len() > MAX_FILE {
        return Err(format!("클립 파일이 {} 바이트 — 최대 {MAX_FILE}", bytes.len()));
    }
    let v: Value = serde_json::from_slice(bytes).map_err(|e| format!("JSON 이 아니다: {e}"))?;
    match &v["animations"] {
        Value::Object(_) => parse_bedrock(&v, o),
        Value::Array(_) => parse_bbmodel(&v, o),
        _ => Err("animations 가 없다 (Bedrock animation.json · GeckoLib · bbmodel 이 아니다)".into()),
    }
}

/// 자원 묶음(`mc189-res` 커스텀 섹션 본문)의 항목 (이름, 바이트) — 클라 `src/mods/res.rs` 와 같은 꼴, 검사는 클라가 적재 때 한다
pub fn bundle_entries(body: &[u8]) -> Vec<(String, &[u8])> {
    let mut out = Vec::new();
    let u32_at = |p: usize| body.get(p..p + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    let Some(n) = u32_at(0) else { return out };
    let mut p = 4;
    for _ in 0..n.min(512) {
        let Some(&nl) = body.get(p) else { break };
        p += 1;
        let Some(name) = body.get(p..p + nl as usize).and_then(|b| std::str::from_utf8(b).ok()) else { break };
        p += nl as usize;
        let Some(len) = u32_at(p) else { break };
        p += 4;
        let Some(bytes) = body.get(p..p + len) else { break };
        p += len;
        out.push((name.to_string(), bytes));
    }
    out
}

/// 묶음 파일 이름이 클립 파일인가
pub fn is_clip_file(name: &str) -> bool {
    name.ends_with(".animation.json") || name.ends_with(".bbmodel")
}

/// 전역 클립 이름 `모드id:이름` 나누기. `:` 가 없으면 (기본 모드, 이름)
pub fn split_name<'a>(full: &'a str, my_mod: &'a str) -> (&'a str, &'a str) {
    match full.split_once(':') {
        Some((m, n)) if !m.is_empty() => (m, n),
        _ => (my_mod, full),
    }
}

// ═════════════════════════════ 서버 → 클라 패킷 (S3F gesshoku:anim, 빅엔디언) ═════════════════════════════

/// 재생 하나
#[derive(Clone, Debug, PartialEq)]
pub struct PlayMsg {
    pub eid: i32,
    /// 서버 쪽 칸 (모드마다 따로 — 클라는 (주인 모드, 칸) 으로 묶는다)
    pub slot: u8,
    pub prio: i8,
    pub flags: u32,
    pub fade_in: f32,
    pub fade_out: f32,
    pub speed: f32,
    pub weight: f32,
    /// 지금 이 층의 재생 시간 (초) — 늦게 들어온 사람도 진행 중 위치부터
    pub time: f32,
    /// 시작한 모드 id (층 주인)
    pub owner: String,
    /// `모드id:이름`
    pub clip: String,
    /// 뼈 가림 (이름, 가중치). 빈 목록 = 전부 1
    pub mask: Vec<(String, f32)>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Msg {
    Play(PlayMsg),
    /// slot 0xFF = 그 주인의 모든 칸
    Stop { eid: i32, owner: String, slot: u8, fade: f32 },
}

fn put_str(o: &mut Vec<u8>, s: &str) {
    let b = &s.as_bytes()[..s.len().min(255)];
    o.push(b.len() as u8);
    o.extend_from_slice(b);
}

struct Rd<'a> {
    b: &'a [u8],
    p: usize,
}

impl<'a> Rd<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let s = self.b.get(self.p..self.p + n)?;
        self.p += n;
        Some(s)
    }
    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }
    fn i32(&mut self) -> Option<i32> {
        self.take(4).map(|b| i32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn u32(&mut self) -> Option<u32> {
        self.i32().map(|x| x as u32)
    }
    fn f32(&mut self) -> Option<f32> {
        self.take(4).map(|b| f32::from_be_bytes([b[0], b[1], b[2], b[3]])).filter(|x| x.is_finite())
    }
    fn str(&mut self) -> Option<String> {
        let n = self.u8()? as usize;
        String::from_utf8(self.take(n)?.to_vec()).ok()
    }
}

impl Msg {
    pub fn encode(&self) -> Vec<u8> {
        let mut o = Vec::with_capacity(64);
        match self {
            Msg::Play(p) => {
                o.push(1);
                o.extend(p.eid.to_be_bytes());
                o.push(p.slot);
                o.push(p.prio as u8);
                o.extend(p.flags.to_be_bytes());
                for f in [p.fade_in, p.fade_out, p.speed, p.weight, p.time] {
                    o.extend(f.to_be_bytes());
                }
                put_str(&mut o, &p.owner);
                put_str(&mut o, &p.clip);
                o.push(p.mask.len().min(32) as u8);
                for (n, w) in p.mask.iter().take(32) {
                    put_str(&mut o, n);
                    o.extend(w.to_be_bytes());
                }
            }
            Msg::Stop { eid, owner, slot, fade } => {
                o.push(2);
                o.extend(eid.to_be_bytes());
                put_str(&mut o, owner);
                o.push(*slot);
                o.extend(fade.to_be_bytes());
            }
        }
        o
    }

    pub fn decode(b: &[u8]) -> Option<Msg> {
        let mut r = Rd { b, p: 0 };
        let m = match r.u8()? {
            1 => {
                let eid = r.i32()?;
                let slot = r.u8()?;
                let prio = r.u8()? as i8;
                let flags = r.u32()? & flag::ALL;
                let (fade_in, fade_out, speed, weight, time) = (r.f32()?, r.f32()?, r.f32()?, r.f32()?, r.f32()?);
                let owner = r.str()?;
                let clip = r.str()?;
                let n = r.u8()? as usize;
                let mut mask = Vec::with_capacity(n);
                for _ in 0..n.min(32) {
                    mask.push((r.str()?, r.f32()?));
                }
                if slot > MAX_SLOT || clip.len() > MAX_NAME || owner.is_empty() {
                    return None;
                }
                Msg::Play(PlayMsg { eid, slot, prio, flags, fade_in, fade_out, speed, weight, time, owner, clip, mask })
            }
            2 => Msg::Stop { eid: r.i32()?, owner: r.str()?, slot: r.u8()?, fade: r.f32()? },
            _ => return None,
        };
        (r.p == b.len()).then_some(m)
    }
}

/// 가림 글 `right_arm,left_arm:0.5,*:0` → (이름, 가중치). `*` 는 나머지 뼈의 기본값 (없으면 1 — 적은 뼈만 바꿈).
/// 이름만 적으면 1. 글자가 틀리면 Err
pub fn parse_mask(s: &str) -> Result<Vec<(String, f32)>, String> {
    let mut out = Vec::new();
    for part in s.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let (n, w) = match part.split_once(':') {
            Some((n, w)) => (n.trim(), w.trim().parse::<f32>().map_err(|_| format!("가림 `{part}` 의 가중치가 숫자가 아니다"))?),
            None => (part, 1.0),
        };
        if n.is_empty() || n.len() > 32 || !w.is_finite() {
            return Err(format!("가림 `{part}` 이 틀렸다"));
        }
        let n = if n == "*" { "*".to_string() } else { canon(n, false) };
        out.push((n, w.clamp(0.0, 1.0)));
        if out.len() > 32 {
            return Err("가림은 32 칸까지".into());
        }
    }
    Ok(out)
}

/// 가림에서 뼈 하나의 가중치 (적은 이름 > `*` > 1)
pub fn mask_weight(mask: &[(String, f32)], bone: &str) -> f32 {
    if mask.is_empty() {
        return 1.0;
    }
    if let Some((_, w)) = mask.iter().find(|(n, _)| n == bone) {
        return *w;
    }
    mask.iter().find(|(n, _)| n == "*").map_or(1.0, |(_, w)| *w)
}

/// 좌우 반전 짝 이름 (right_ ↔ left_, _right ↔ _left). 짝이 없으면 None
pub fn mirror_name(n: &str) -> Option<String> {
    if let Some(r) = n.strip_prefix("right_") {
        return Some(format!("left_{r}"));
    }
    if let Some(r) = n.strip_prefix("left_") {
        return Some(format!("right_{r}"));
    }
    if let Some(r) = n.strip_suffix("_right") {
        return Some(format!("{r}_left"));
    }
    if let Some(r) = n.strip_suffix("_left") {
        return Some(format!("{r}_right"));
    }
    None
}
