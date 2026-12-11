//! mods v5 5단계 — 몹 (docs/lanes/mods-v5.md §5·§7·§14).
//!
//! - **정의**: 모드가 `mc_reg.entity_def(json)` 으로 낸다 (양쪽 같은 JSON → 정규 바이트가 등록 해시 `ents-v5` 칸).
//!   히트박스(너비·높이)·체력·속성·소리·드롭·경험치·훅 목록. 숫자 번호는 번호표(32000..32767)에서 세계마다 붙고 바뀌지 않는다.
//! - **서버 몸**: isrv 몹 코드(`mob::Mob`, 종류 [`crate::mob::Kind::V5`])를 그대로 쓴다 — 피해(무적 틱·hurtTime·넉백·갑옷)·죽음(20틱 뒤 사라짐·
//!   경험치)·물리(moveEntityWithHeading)·길찾기(PathNavigate)·시선·점프 도우미가 정품 몹과 같은 코드다. AI 작업 목록만 비어 있고,
//!   그 자리를 모드의 `mc_ent_hook` tick 이 채운다 (도우미는 import `mc_srv_ent`, v5/srvent.rs).
//! - **운반 엔티티**: 프로토콜 47 의 S0F 몹 종류(u8)에는 모드 몹을 넣을 수 없다. 그래서 정품 클라가 아무 문제 없이 받는 **보이지 않는 갑옷 거치대**
//!   (S0E 종류 78 + 메타 0 깃발 0x20) 로 보낸다 — 고른 까닭은 §14. 보내기 바로 앞에 `gesshoku:ent` (eid → 모드 엔티티) 를
//!   v5 확인을 마친 플레이어에게 보내, 우리 클라는 처음부터 거치대가 아니라 모드 모델(v4 mc_anim)·등록 히트박스로 다룬다.
//! - **저장**: 청크 `Entities` 에 `{id:"gesshoku:ent", E:"모드id:이름", D: 모드 바이트, …정품 생물 칸}`. 모드가 빠진 세계에서는
//!   이 태그를 꺼내지 않고 청크에 그대로 둔다 (다시 넣으면 살아남 — 블록 자리표시와 같은 생각).

use crate::nbt::{Compound, Tag};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// 청크 Entities 의 id (정품 EntityList 에 없는 이름 — 정품 서버는 읽을 때 건너뛴다)
pub const SAVE_ID: &str = "gesshoku:ent";
/// 클라 채널: eid → 모드 엔티티
pub const CH_ENT: &str = "gesshoku:ent";
/// 운반 엔티티: 정품 S0E 물체 종류 78 (EntityArmorStand, la/lh.c 가 거치대에 쓰는 번호)
pub const CARRIER_OBJECT: u8 = 78;
/// 모드 바이트(D) 최대 (엔티티 하나)
pub const DATA_MAX: usize = 4096;
/// 정의 JSON 최대
pub const MAX_DEF_JSON: usize = 16 << 10;
/// 드롭 줄 최대
pub const MAX_DROPS: usize = 8;

/// 훅 사건 번호 (`mc_ent_hook(ev, ent, eid, src, by, amount)`) 와 정의 JSON `hooks` 이름
pub mod hook {
    /// 몹 틱마다 — 정품 ps.bK updateEntityActionState 의 작업(tasks) 자리. 길·이동·시선·점프 도우미는 이 뒤 같은 틱에 돈다
    pub const TICK: i32 = 1;
    /// 맞음 (pr.a(ow, float) attackEntityFrom 이 참) — src 원인·by 때린 쪽(-1 없음)·amount 피해 (갑옷 전)
    pub const HURT: i32 = 2;
    /// 죽음 (pr.a(ow) onDeath) — src·by. 정의 drops 는 이미 떨궜다
    pub const DEATH: i32 = 3;
    /// 세계에 처음 들어옴 (`mc_srv_ent.spawn`·/summon — 저장에서 읽을 때는 안 부름)
    pub const SPAWN: i32 = 4;
    pub const NAMES: [(&str, i32); 4] = [("tick", TICK), ("hurt", HURT), ("death", DEATH), ("spawn", SPAWN)];
    pub const fn bit(ev: i32) -> u8 {
        1 << ev
    }
}

/// 피해 원인 번호 (훅 src)
pub mod src {
    pub const OTHER: i32 = 0;
    pub const PLAYER: i32 = 1;
    pub const MOB: i32 = 2;
    pub const ARROW: i32 = 3;
    pub const EXPLOSION: i32 = 4;
    pub const FIRE: i32 = 5;
    pub const LAVA: i32 = 6;
    pub const DROWN: i32 = 7;
    pub const FALL: i32 = 8;
    pub const VOID: i32 = 9;
    pub const MAGIC: i32 = 10;
    pub const WALL: i32 = 11;
}

/// 드롭 한 줄 (`minecraft:이름` 또는 v5 블록·아이템 `모드id:이름`)
#[derive(Clone, Debug, PartialEq)]
pub struct EntDrop {
    pub item: String,
    pub min: u8,
    pub max: u8,
    pub meta: i16,
    pub chance: f32,
}

/// 엔티티 정의 (등록 데이터 — 양쪽 같음)
#[derive(Clone, Debug, PartialEq)]
pub struct EntDef {
    /// `모드id:이름`
    pub name: String,
    /// 히트박스 (pk.a(float, float) setSize) — 서버 충돌·피격·클라 겨누기 모두 이 값
    pub width: f32,
    pub height: f32,
    /// pk.aS getEyeHeight (기본 높이 × 0.85)
    pub eye: f32,
    /// generic.maxHealth
    pub health: f32,
    /// generic.movementSpeed (pr.aX 기본 0.7)
    pub speed: f64,
    /// generic.followRange (ps.aX 기본 16) — 길찾기 거리
    pub follow: f64,
    /// generic.knockbackResistance (0..1)
    pub kb_resist: f64,
    /// generic.attackDamage (`mc_srv_ent.attack` 이 쓴다, vv.aX 기본 2)
    pub attack: f64,
    /// ps.b_ experienceValue
    pub xp: i32,
    /// ps.z / pr.bo / pr.bp — 빈 문자열 = 소리 없음
    pub living_sound: &'static str,
    pub hurt_sound: &'static str,
    pub death_sound: &'static str,
    /// ps.w getTalkInterval
    pub talk: i32,
    /// pk.ab isImmuneToFire
    pub fire_immune: bool,
    /// 멀리 가면 사라짐 (ps.D despawnEntity 의 C() canDespawn). 기본 false
    pub despawn: bool,
    /// ---- eng3 ---- 걸이 전용 엔티티 (정품 `un` EntityHanging — 그림·액자 꼴). 체력·무적 틱·넉백·죽음 대신 맞으면 부서진다:
    /// 플레이어 주먹은 `un.l(pk)` hitByEntity → `un.a(ow.a(wn), 0)`, 화살·폭발·눈덩이·번개·떨어지는 블록·모드 hurt 는 `un.a(ow, float)`.
    /// 불·용암·익사·낙하·벽 낌 같은 몸 피해는 안 받는다 (`un.t_` 가 pk.K 를 안 부름, pr 이 아님).
    /// `hurt` 훅이 있으면 부수지 않고 사건만 (모드가 `se::remove` 로 부수거나 무시), 없으면 정품처럼 바로 사라지고 정의 drops 를 떨군다
    pub hanging: bool,
    pub drops: Vec<EntDrop>,
    /// 받을 훅 비트 ([`hook::bit`])
    pub hooks: u8,
    // ---- ctab ---- 크리에이티브 소환 알 (정품 pm.a EntityEggInfo 의 바탕색·점색). None = 알 없음 (`"egg": false`, 정품 거인·용·위더처럼).
    // 그리기·탭에만 쓰므로 등록 해시(canon)에 안 넣는다 — 같은 wasm 이 양쪽에서 같은 JSON 을 읽는다
    pub egg: Option<[u32; 2]>,
    // ---- ctab ---- 보이는 이름 (알 이름 「스폰 …」 의 뒤, 정품 entity.X.name 자리). 기본 = 등록 이름. 해시에 안 넣는다
    pub display: String,
}

// ---- ctab ---- 알 색 기본값: 등록 이름 FNV-1a 해시 → 바탕(밝음)·점(어두움, 색상 150° 돌림). 정의에 `egg` 가 없을 때
pub fn default_egg(full: &str) -> [u32; 2] {
    let mut h: u32 = 0x811c_9dc5;
    for b in full.bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    let hue = (h % 360) as f32;
    let hsv = |hd: f32, s: f32, v: f32| -> u32 {
        let c = v * s;
        let hp = (hd % 360.0) / 60.0;
        let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
        let (r, g, b) = match hp as u32 {
            0 => (c, x, 0.0),
            1 => (x, c, 0.0),
            2 => (0.0, c, x),
            3 => (0.0, x, c),
            4 => (x, 0.0, c),
            _ => (c, 0.0, x),
        };
        let m = v - c;
        let q = |f: f32| ((f + m) * 255.0).round().clamp(0.0, 255.0) as u32;
        q(r) << 16 | q(g) << 8 | q(b)
    };
    let s1 = 0.45 + ((h >> 9) & 0xFF) as f32 / 255.0 * 0.3;
    [hsv(hue, s1, 0.78), hsv(hue + 150.0, 0.7, 0.32 + ((h >> 17) & 0x3F) as f32 / 63.0 * 0.2)]
}

// ---- ctab ---- `egg`: 없음 = 기본값, false = 알 없음, [바탕, 점] (정수 0xRRGGBB 또는 "#rrggbb")
fn egg_field(v: &serde_json::Value, full: &str) -> Result<Option<[u32; 2]>, String> {
    let col = |x: &serde_json::Value| -> Result<u32, String> {
        match x {
            serde_json::Value::Number(n) => n.as_u64().filter(|&c| c <= 0xFF_FFFF).map(|c| c as u32).ok_or_else(|| "egg 색은 0..0xFFFFFF".to_string()),
            serde_json::Value::String(s) => s.strip_prefix('#').filter(|h| h.len() == 6).and_then(|h| u32::from_str_radix(h, 16).ok()).ok_or_else(|| format!("egg 색 `{s}` 는 \"#rrggbb\" 여야 한다")),
            _ => Err("egg 색은 정수나 \"#rrggbb\"".into()),
        }
    };
    match v.get("egg") {
        None | Some(serde_json::Value::Null) | Some(serde_json::Value::Bool(true)) => Ok(Some(default_egg(full))),
        Some(serde_json::Value::Bool(false)) => Ok(None),
        Some(serde_json::Value::Array(a)) if a.len() == 2 => Ok(Some([col(&a[0])?, col(&a[1])?])),
        Some(_) => Err("`egg` 는 false 나 [바탕색, 점색] 이어야 한다".into()),
    }
}

/// 문자열을 'static 으로 (정의는 세계를 열 때 몇 개뿐 — 같은 문자열은 한 번만 새게)
fn intern(s: &str) -> &'static str {
    static POOL: Mutex<Option<HashMap<String, &'static str>>> = Mutex::new(None);
    let mut g = POOL.lock().unwrap_or_else(|e| e.into_inner());
    let m = g.get_or_insert_with(HashMap::new);
    if let Some(v) = m.get(s) {
        return v;
    }
    let v: &'static str = Box::leak(s.to_string().into_boxed_str());
    m.insert(s.to_string(), v);
    v
}

fn num(v: &serde_json::Value, k: &str, lo: f64, hi: f64, def: f64) -> Result<f64, String> {
    match v.get(k) {
        None | Some(serde_json::Value::Null) => Ok(def),
        Some(x) => {
            let f = x.as_f64().ok_or_else(|| format!("`{k}` 는 숫자여야 한다"))?;
            if !f.is_finite() || f < lo || f > hi {
                return Err(format!("`{k}` = {f} 가 {lo}..{hi} 밖이다"));
            }
            Ok(f)
        }
    }
}

fn sound(v: &serde_json::Value, k: &str, def: &str) -> Result<&'static str, String> {
    match v.get(k) {
        None | Some(serde_json::Value::Null) => Ok(intern(def)),
        Some(serde_json::Value::String(s)) => {
            if s.len() > 64 || !s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'.')) {
                return Err(format!("`{k}` 소리 이름 `{s}` 는 [a-z0-9_.]{{0,64}} 여야 한다"));
            }
            Ok(intern(s))
        }
        Some(_) => Err(format!("`{k}` 는 문자열이어야 한다")),
    }
}

fn boolean(v: &serde_json::Value, k: &str) -> Result<bool, String> {
    match v.get(k) {
        None | Some(serde_json::Value::Null) => Ok(false),
        Some(serde_json::Value::Bool(b)) => Ok(*b),
        Some(_) => Err(format!("`{k}` 는 true/false 여야 한다")),
    }
}

/// ---- rtmgaps2 ---- 정의 `width`·`height` 하한 (예전 0.1)
pub const MIN_SIZE: f64 = 0.05;

impl EntDef {
    /// 정의 JSON 읽기 (칸 표는 docs/lanes/mods-v5.md §14)
    pub fn parse(mod_id: &str, json: &[u8]) -> Result<EntDef, String> {
        if json.len() > MAX_DEF_JSON {
            return Err(format!("엔티티 정의가 {MAX_DEF_JSON} 바이트를 넘는다"));
        }
        let v: serde_json::Value = serde_json::from_slice(json).map_err(|e| format!("엔티티 정의 JSON 오류: {e}"))?;
        if !v.is_object() {
            return Err("엔티티 정의는 JSON 객체여야 한다".into());
        }
        let name = v.get("name").and_then(|x| x.as_str()).ok_or("엔티티 정의에 `name` 이 없다")?;
        if !super::valid_name(name) {
            return Err(format!("등록 이름 `{name}` 이 [a-z0-9_./]{{1,64}} 가 아니다"));
        }
        // pk 기본 setSize(0.6, 1.8)
        // ---- RTM-B ---- 너비 4 → 8 (RTM NGT-1 비행기 5 — 정품 거대 몹 ghast 4 · 위더 0.9 · 용 16)
        // ---- rtmgaps2 ---- 하한 0.1 → 0.05 (RTM 원본 setSize: 총알 EntityBullet 0.05 · 화물 EntityItemContainer 등 0.0625).
        // 값은 정규 바이트에 f32 비트로 들어가 기존 정의 해시는 그대로
        let width = num(&v, "width", MIN_SIZE, 8.0, 0.6)? as f32;
        let height = num(&v, "height", MIN_SIZE, 8.0, 1.8)? as f32;
        let eye = num(&v, "eye", 0.0, height as f64, (height * 0.85) as f64)? as f32;
        let health = num(&v, "health", 1.0, 1024.0, 20.0)? as f32;
        let speed = num(&v, "speed", 0.0, 1024.0, 0.699999988079071)?;
        let follow = num(&v, "follow", 0.0, 2048.0, 16.0)?;
        let kb_resist = num(&v, "kb_resist", 0.0, 1.0, 0.0)?;
        let attack = num(&v, "attack", 0.0, 2048.0, 2.0)?;
        let xp = num(&v, "xp", 0.0, 1000.0, 0.0)? as i32;
        let talk = num(&v, "talk_interval", 1.0, 100000.0, 80.0)? as i32;
        let mut hooks = 0u8;
        if let Some(h) = v.get("hooks") {
            let a = h.as_array().ok_or("`hooks` 는 이름 목록이어야 한다")?;
            for x in a {
                let n = x.as_str().ok_or("`hooks` 원소는 문자열이어야 한다")?;
                let ev = hook::NAMES.iter().find(|(k, _)| *k == n).map(|(_, e)| *e).ok_or_else(|| format!("훅 `{n}` 를 모른다 (tick·hurt·death·spawn)"))?;
                hooks |= hook::bit(ev);
            }
        }
        let mut drops = Vec::new();
        if let Some(d) = v.get("drops") {
            let a = d.as_array().ok_or("`drops` 는 목록이어야 한다")?;
            if a.len() > MAX_DROPS {
                return Err(format!("drops 는 {MAX_DROPS} 줄까지"));
            }
            for x in a {
                let item = x.get("item").and_then(|i| i.as_str()).ok_or("drops 줄에 `item` 이 없다")?;
                // 정품 아이템(minecraft:이름) 또는 v5 블록·아이템(모드id:이름, 4단계) — 이름은 떨굴 때 이 세계 번호로
                let ok = item.len() <= 97 && item.split_once(':').is_some_and(|(ns, n)| (ns == "minecraft" || super::valid_id(ns)) && super::valid_name(n));
                if !ok {
                    return Err(format!("드롭 `{item}` 는 `minecraft:이름` 이나 `모드id:이름` 이어야 한다"));
                }
                let (min, max) = match x.get("count") {
                    None | Some(serde_json::Value::Null) => (1, 1),
                    Some(serde_json::Value::Array(c)) if c.len() == 2 => {
                        let a = c[0].as_u64().filter(|&n| n <= 64).ok_or("count [최소, 최대] 는 0..64")? as u8;
                        let b = c[1].as_u64().filter(|&n| n <= 64).ok_or("count [최소, 최대] 는 0..64")? as u8;
                        if a > b {
                            return Err("count 최소가 최대보다 크다".into());
                        }
                        (a, b)
                    }
                    Some(c) => {
                        let n = c.as_u64().filter(|&n| n <= 64).ok_or("count 는 0..64 또는 [최소, 최대]")? as u8;
                        (n, n)
                    }
                };
                let meta = num(x, "meta", 0.0, 32767.0, 0.0)? as i16;
                let chance = num(x, "chance", 0.0, 1.0, 1.0)? as f32;
                drops.push(EntDrop { item: item.to_string(), min, max, meta, chance });
            }
        }
        // ---- ctab ----
        let full = format!("{mod_id}:{name}");
        let egg = egg_field(&v, &full)?;
        let display = match v.get("display") {
            None | Some(serde_json::Value::Null) => full.clone(),
            Some(serde_json::Value::String(d)) if !d.trim().is_empty() && d.chars().count() <= 64 => d.clone(),
            Some(_) => return Err("`display` 는 1..64 글자 문자열이어야 한다".into()),
        };
        Ok(EntDef {
            name: full,
            width,
            height,
            eye,
            health,
            speed,
            follow,
            kb_resist,
            attack,
            xp,
            // ps 기본 z() null · pr.bo "game.neutral.hurt" · pr.bp "game.neutral.die" (py EntityCreature 는 안 덮음)
            living_sound: sound(&v, "living_sound", "")?,
            hurt_sound: sound(&v, "hurt_sound", "game.neutral.hurt")?,
            death_sound: sound(&v, "death_sound", "game.neutral.die")?,
            talk,
            fire_immune: boolean(&v, "fire_immune")?,
            despawn: boolean(&v, "despawn")?,
            hanging: boolean(&v, "hanging")?, // ---- eng3 ----
            drops,
            hooks,
            egg,
            display,
        })
    }

    /// 정규 바이트 (등록 해시 `ents-v5` 칸)
    pub fn canon(&self) -> Vec<u8> {
        let mut o = Vec::new();
        let s = |o: &mut Vec<u8>, t: &str| {
            o.extend((t.len() as u16).to_be_bytes());
            o.extend(t.as_bytes());
        };
        s(&mut o, &self.name);
        for f in [self.width, self.height, self.eye, self.health] {
            o.extend(f.to_bits().to_be_bytes());
        }
        for f in [self.speed, self.follow, self.kb_resist, self.attack] {
            o.extend(f.to_bits().to_be_bytes());
        }
        o.extend(self.xp.to_be_bytes());
        s(&mut o, self.living_sound);
        s(&mut o, self.hurt_sound);
        s(&mut o, self.death_sound);
        o.extend(self.talk.to_be_bytes());
        // ---- eng3 ---- 걸이 깃발 bit2 (안 쓰면 0 → 옛 모드 해시 그대로)
        o.push(self.fire_immune as u8 | (self.despawn as u8) << 1 | (self.hanging as u8) << 2);
        o.push(self.hooks);
        o.push(self.drops.len() as u8);
        for d in &self.drops {
            s(&mut o, &d.item);
            o.extend([d.min, d.max]);
            o.extend(d.meta.to_be_bytes());
            o.extend(d.chance.to_bits().to_be_bytes());
        }
        o
    }

    #[inline]
    pub fn wants(&self, ev: i32) -> bool {
        (0..8).contains(&ev) && self.hooks & hook::bit(ev) != 0
    }
}

// ------------------------------------------------------------------ 세계의 엔티티 묶음

/// 세계 하나의 v5 엔티티: 번호 → 정의 (모드가 빠진 이름은 없다 — 그 태그는 청크에 그대로 남는다)
#[derive(Default)]
pub struct EntSet {
    defs: HashMap<u16, Arc<EntDef>>,
    by_name: HashMap<String, u16>,
}

impl EntSet {
    pub fn new(list: impl IntoIterator<Item = (u16, EntDef)>) -> EntSet {
        let mut s = EntSet::default();
        for (n, d) in list {
            if super::Kind::of_num(n) != Some(super::Kind::Entity) {
                continue;
            }
            s.by_name.insert(d.name.clone(), n);
            s.defs.insert(n, Arc::new(d));
        }
        s
    }
    /// 번호표 + 살아 있는 등록 결과
    pub fn from_table<'a>(map: impl IntoIterator<Item = (&'a String, &'a u16)>, regs: impl IntoIterator<Item = &'a super::Reg>) -> EntSet {
        let mut live: HashMap<&str, &EntDef> = HashMap::new();
        for r in regs {
            for d in &r.ents {
                live.insert(d.name.as_str(), d);
            }
        }
        EntSet::new(map.into_iter().filter(|(_, n)| super::Kind::of_num(**n) == Some(super::Kind::Entity)).filter_map(|(name, &n)| live.get(name.as_str()).map(|d| (n, (*d).clone()))))
    }
    pub fn def(&self, num: u16) -> Option<&Arc<EntDef>> {
        self.defs.get(&num)
    }
    pub fn num(&self, name: &str) -> Option<u16> {
        self.by_name.get(name).copied()
    }
    pub fn is_empty(&self) -> bool {
        self.defs.is_empty()
    }
    pub fn len(&self) -> usize {
        self.defs.len()
    }
    pub fn iter(&self) -> impl Iterator<Item = (u16, &Arc<EntDef>)> {
        self.defs.iter().map(|(n, d)| (*n, d))
    }
}

thread_local! {
    static CUR: RefCell<Option<Arc<EntSet>>> = const { RefCell::new(None) };
}

/// 이 스레드의 v5 엔티티 묶음 (서버 스레드·클라 게임 스레드). None = 없음
pub fn install(s: Option<Arc<EntSet>>) {
    CUR.with(|c| *c.borrow_mut() = s);
}

pub fn current() -> Option<Arc<EntSet>> {
    CUR.with(|c| c.borrow().clone())
}

/// 이름 → (번호, 정의)
pub fn by_name(name: &str) -> Option<(u16, Arc<EntDef>)> {
    CUR.with(|c| c.borrow().as_ref().and_then(|s| s.num(name).and_then(|n| s.def(n).map(|d| (n, d.clone())))))
}

pub fn def(num: u16) -> Option<Arc<EntDef>> {
    CUR.with(|c| c.borrow().as_ref().and_then(|s| s.def(num).cloned()))
}

// ------------------------------------------------------------------ 몹 상태 (mob::Extra::V5)

/// 훅에 넘길 사건 하나 (몹 틱 안에서 생긴 피해·죽음은 그 자리에서 wasm 을 못 부른다 — 쌓았다가 [`dispatch`] 가 부른다)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ev {
    pub ev: i32,
    pub src: i32,
    pub by: i32,
    pub amount: f32,
}

/// 모드 몹 하나의 v5 상태
#[derive(Clone, Debug)]
pub struct V5Mob {
    /// 이 세계 번호
    pub num: u16,
    pub def: Arc<EntDef>,
    /// 모드 바이트 (`mc_srv_ent.data_set`, 저장 D)
    pub data: Vec<u8>,
    /// 아직 안 부른 훅 사건
    pub events: Vec<Ev>,
    /// ---- mods v7 몸 ---- 물리 깃발·좌석 (저장 태그 V7)
    pub v7: crate::v7::MobV7,
}

/// 원인 번호 (living::Source → 훅 src)
pub fn src_code(s: &crate::mob::living::Source) -> i32 {
    use crate::mob::living::Source as S;
    match s {
        S::Player { .. } => src::PLAYER,
        S::Mob { .. } => src::MOB,
        S::Arrow { .. } => src::ARROW,
        S::Explosion { .. } => src::EXPLOSION,
        S::OnFire => src::FIRE,
        S::Lava => src::LAVA,
        S::Drown => src::DROWN,
        S::Fall => src::FALL,
        S::OutOfWorld => src::VOID,
        S::Magic { .. } | S::PotionMagic | S::Wither => src::MAGIC,
        S::InWall => src::WALL,
        _ => src::OTHER,
    }
}

/// ---- eng3 ---- 걸이 전용 모드 엔티티인가 (정의 `"hanging": true`)
pub fn is_hanging(m: &crate::mob::Mob) -> bool {
    matches!(&m.x, crate::mob::Extra::V5(v) if v.def.hanging)
}

/// ---- eng3 ---- 걸이 엔티티가 받는 피해 원인: 플레이어·몹·화살(눈덩이·낚싯대 같은 던진 것 포함)·폭발·번개·떨어지는 블록·/kill.
/// 정품 un 은 pk.K(불·용암)·pr(익사·낙하·벽 낌)를 안 거치고, 물약·가디언 광선·가시(간접 마법)는 산 것(pr)만 고르므로 그 원인은 오지 않는다
pub fn hanging_takes(s: &crate::mob::living::Source) -> bool {
    use crate::mob::living::Source as S;
    matches!(s, S::Player { .. } | S::Mob { .. } | S::Arrow { .. } | S::Explosion { .. } | S::Lightning | S::Anvil | S::FallingBlock | S::OutOfWorld)
}

/// living.rs attack_base 끝 / on_death 에서: 받는 훅이면 사건을 쌓는다
pub fn queue(m: &mut crate::mob::Mob, ev: i32, s: &crate::mob::living::Source, amount: f32) {
    if let crate::mob::Extra::V5(v) = &mut m.x {
        if v.def.wants(ev) && v.events.len() < 64 {
            v.events.push(Ev { ev, src: src_code(s), by: s.entity().unwrap_or(-1), amount });
        }
    }
}

/// 새 모드 몹 (아직 세계 밖). isrv 몹 코드 그대로 + 정의의 크기·속성. AI 작업 목록은 빈 채
pub fn new_mob(num: u16, def: Arc<EntDef>, x: f64, y: f64, z: f64, seed: i64) -> crate::mob::Mob {
    let mut m = crate::mob::Mob::new(crate::mob::Kind::V5, x, y, z, seed);
    m.attrs = crate::mob::kinds::Attrs { max_health: def.health as f64, follow: def.follow, kb_resist: def.kb_resist, speed: def.speed, attack: def.attack };
    m.health = def.health;
    m.tasks = Default::default();
    m.targets = Default::default();
    m.x = crate::mob::Extra::V5(Box::new(V5Mob { num, def, data: Vec::new(), events: Vec::new(), v7: Default::default() }));
    m.refresh_size();
    m
}

// ------------------------------------------------------------------ 저장

/// 이 태그가 지금 살아 있는 모드 엔티티인가 (모드가 빠졌으면 false → 청크에 그대로 남는다)
pub fn is_live_tag(t: &Compound) -> bool {
    t.str("id") == SAVE_ID && by_name(t.str("E")).is_some()
}

/// 저장 태그 → 몹 (모드가 없으면 None)
pub fn read(t: &Compound, seed: i64) -> Option<crate::mob::Mob> {
    let (num, def) = by_name(t.str("E"))?;
    let pos: Vec<f64> = t.list("Pos").iter().map(|v| v.float().unwrap_or(0.0)).collect();
    if pos.len() != 3 {
        return None;
    }
    let mut m = new_mob(num, def, pos[0], pos[1], pos[2], seed);
    crate::mob::store::read_into(&mut m, t);
    if let crate::mob::Extra::V5(v) = &mut m.x {
        if let Some(Tag::Bytes(b)) = t.get("D") {
            v.data = b.iter().take(DATA_MAX).copied().collect();
        }
        // ---- mods v7 몸 ----
        if let Some(Tag::Bytes(b)) = t.get("V7") {
            v.v7 = crate::v7::MobV7::load(b);
        }
    }
    Some(m)
}

/// store::write 의 몹별 칸 (id 는 Kind::V5.name() = SAVE_ID)
pub fn write(m: &crate::mob::Mob, t: &mut Compound) {
    if let crate::mob::Extra::V5(v) = &m.x {
        t.set("E", Tag::Str(v.def.name.clone()));
        t.set("D", Tag::Bytes(v.data.clone()));
        // ---- mods v7 몸 ---- (기본값이면 안 씀 — v5 모드 저장 바이트 그대로)
        let b = v.v7.save();
        if !b.is_empty() {
            t.set("V7", Tag::Bytes(b));
        }
    }
}

// ------------------------------------------------------------------ 클라에 알리기

/// S3F `gesshoku:ent`: eid i32be · 번호 u16be · 이름(u16be 길이 + utf8). 운반 엔티티 S0E 바로 앞에
pub fn ent_packet(eid: i32, num: u16, name: &str) -> crate::proto::Out {
    let mut d = Vec::with_capacity(8 + name.len());
    d.extend(eid.to_be_bytes());
    d.extend(num.to_be_bytes());
    d.extend((name.len() as u16).to_be_bytes());
    d.extend(name.as_bytes());
    let mut o = crate::proto::Out::id(0x3F);
    o.string(CH_ENT).bytes(&d);
    o
}

/// `gesshoku:ent` 풀기 → (eid, 번호, 이름)
pub fn decode_ent(d: &[u8]) -> Option<(i32, u16, &str)> {
    let eid = i32::from_be_bytes(d.get(0..4)?.try_into().ok()?);
    let num = u16::from_be_bytes(d.get(4..6)?.try_into().ok()?);
    let n = u16::from_be_bytes(d.get(6..8)?.try_into().ok()?) as usize;
    let name = std::str::from_utf8(d.get(8..8 + n)?).ok()?;
    (d.len() == 8 + n).then_some((eid, num, name))
}

/// 운반 엔티티 S0E (정품 lh.c → new fk(pk, 78) — 갑옷 거치대의 물체 자료는 0)
pub fn carrier_spawn(m: &crate::mob::Mob) -> crate::proto::Out {
    let fl = |v: f64| v.floor() as i32;
    let mut o = crate::proto::Out::id(0x0E);
    o.varint(m.eid).u8(CARRIER_OBJECT);
    o.i32(fl(m.b.pos.x * 32.0)).i32(fl(m.b.pos.y * 32.0)).i32(fl(m.b.pos.z * 32.0));
    // fk: pitch 다음 yaw (S0E 순서)
    o.i8((m.pitch * 256.0 / 360.0).floor() as i32 as i8).i8((m.yaw * 256.0 / 360.0).floor() as i32 as i8);
    o.i32(0);
    o
}

/// 운반 엔티티 메타: 정품 거치대(um.h)에 있는 칸만 — pk 0~4 · pr 6~9 · um 10. ps 15(NoAI)는 거치대에서 Rotations(15) 칸이라 보내면
/// 정품 클라가 ClassCastException 으로 끊긴다 → 안 보낸다. 0 깃발에 0x20(보이지 않음)을 늘 세운다.
pub fn carrier_meta(o: &mut crate::proto::Out, m: &crate::mob::Mob) {
    let mut flags = 0x20i8;
    if m.fire > 0 {
        flags |= 1;
    }
    let (color, ambient, _) = crate::mob::effects::metadata(m);
    o.u8(0).i8(flags);
    o.u8((1 << 5) | 1).i16(m.air as i16);
    o.u8((4 << 5) | 2).string(&m.custom_name);
    o.u8(3).i8(0);
    o.u8(4).i8(0);
    o.u8((3 << 5) | 6).f32(m.health);
    o.u8((2 << 5) | 7).i32(color);
    o.u8(8).i8(ambient as i8);
    o.u8(9).i8(m.arrows as i8);
    // um 10: 작음 1·중력 없음 2·팔 4·받침 없음 8·마커 16 — 모두 0 (정품 클라 거치대 상자는 0.5×1.975)
    o.u8(10).i8(0);
    o.u8(0x7F);
}

// ------------------------------------------------------------------ 만들기·/summon

/// 이 세계에 모드 몹 하나를 넣는다 (spawn 훅 사건을 쌓음). eid
pub fn spawn(srv: &mut crate::server::Server, num: u16, def: Arc<EntDef>, x: f64, y: f64, z: f64) -> i32 {
    let seed = srv.mobs.rng().next_long();
    let mut m = new_mob(num, def.clone(), x, y, z, seed);
    // ps 생성자: yaw = rand × 360 (mob::summon 과 같다)
    let yaw = m.rng.next_float() * 360.0;
    m.place(x, y, z, yaw, 0.0);
    if def.wants(hook::SPAWN) {
        if let crate::mob::Extra::V5(v) = &mut m.x {
            v.events.push(Ev { ev: hook::SPAWN, src: src::OTHER, by: -1, amount: 0.0 });
        }
    }
    crate::mob::add(srv, m)
}

/// `/summon 모드id:이름 [x y z]` (cmd_item.rs summon 맨 앞 갈래). 모드 엔티티 이름이 아니면 None
pub fn summon_cmd(srv: &mut crate::server::Server, name: &str, x: f64, y: f64, z: f64) -> Option<Vec<String>> {
    let (num, def) = by_name(name)?;
    spawn(srv, num, def, x, y, z);
    Some(vec![crate::cmd_tr::ok("commands.summon.success", &[])])
}

// ------------------------------------------------------------------ 훅 부르기 (서버 스레드)

/// mob::tick 의 몹 틱 앞: 쌓인 사건(spawn·hurt·death) → tick 훅. 그다음 isrv 가 길·이동·시선·점프·물리를 돌린다
pub fn before_mobs(srv: &mut crate::server::Server) {
    #[cfg(feature = "mods")]
    run_hooks(srv, true);
    #[cfg(not(feature = "mods"))]
    let _ = srv;
}

/// mob::tick 의 몹 틱 뒤: 그 틱에 생긴 사건 (불·낙하·떨어짐 피해, 죽음)
pub fn after_mobs(srv: &mut crate::server::Server) {
    #[cfg(feature = "mods")]
    run_hooks(srv, false);
    #[cfg(not(feature = "mods"))]
    let _ = srv;
}

#[cfg(feature = "mods")]
fn run_hooks(srv: &mut crate::server::Server, tick: bool) {
    let Some(v) = srv.v5.as_ref() else { return };
    if v.runner.is_none() {
        return;
    }
    // 부를 몹 (eid, 번호) — 몹 목록을 빌린 채로 wasm 을 부르지 않는다
    let todo: Vec<(i32, u16, bool)> = srv
        .mobs
        .list
        .iter()
        .filter_map(|m| match &m.x {
            crate::mob::Extra::V5(v) if !m.removed => Some((m.eid, v.num, tick && m.alive() && !m.no_ai && v.def.wants(hook::TICK))),
            _ => None,
        })
        .collect();
    for (eid, num, do_tick) in todo {
        let evs = match srv.mobs.list.iter_mut().find(|m| m.eid == eid) {
            Some(m) => match &mut m.x {
                crate::mob::Extra::V5(v) => std::mem::take(&mut v.events),
                _ => continue,
            },
            None => continue,
        };
        for e in evs {
            call(srv, num, eid, e);
        }
        if do_tick && srv.mobs.list.iter().any(|m| m.eid == eid && m.alive()) {
            call(srv, num, eid, Ev { ev: hook::TICK, src: 0, by: -1, amount: 0.0 });
        }
    }
}

/// 실행기를 서버에서 떼어 엔티티 훅 하나 (블록 훅과 같은 예산 창·트랩 규칙). 훅이 깨운 블록 훅은 끝난 뒤 줄 순서대로
#[cfg(feature = "mods")]
fn call(srv: &mut crate::server::Server, num: u16, eid: i32, e: Ev) -> i32 {
    let Some(v) = srv.v5.as_mut() else { return 0 };
    let Some(&(mi, local)) = v.owner.get(&num) else { return 0 };
    if v.busy {
        return 0;
    }
    let Some(mut runner) = v.runner.take() else { return 0 };
    v.busy = true;
    let ptr = srv as *mut crate::server::Server as usize;
    let r = runner.call_ent_hook(ptr, mi, local, e.ev, eid, e.src, e.by, e.amount);
    if let Some(v) = srv.v5.as_mut() {
        v.runner = Some(runner);
        v.busy = false;
    }
    super::logic::drain_pending(srv);
    r
}
