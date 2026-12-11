//! 엔티티 선택자 (@p @a @r @e[...]) — 정품 o.java (PlayerSelector) 를 줄 단위로 옮긴 것.
//!
//! 정품 흐름 (o.b(m, String, Class)):
//! 1. 정규식 `^@([pare])(?:\[([\w=,!-]*)\])?$` 에 맞아야 선택자 (아니면 빈 목록).
//! 2. o.c(String): 앞쪽 이름 없는 값은 차례로 x,y,z,r, 그 뒤는 `키=값` (모르는 키는 그냥 무시).
//! 3. o.b(m, map): type 이 등록된 엔티티 이름이 아니면 빨강 commands.generic.entity.invalidType [type] 을 보내고 빈 목록.
//! 4. 자리 cj = (x|보낸 곳.x, y|보낸 곳.y, z|보낸 곳.z) — 정수.
//! 5. 거르개 o.a(map,kind)·b(l/lm)·c(m)·d(team)·e(score)·f(name)·a(map,cj)(r/rm)·g(rx/ry).
//! 6. 모으기 o.a(map, class, preds, kind, world, cj): dx/dy/dz → 상자, r → 상자, 아니면 kind 별.
//! 7. o.a(list, ...): c 기본값 @p·@r 1, @a·@e 0. p/a/e 는 cj 모서리까지 거리순(안정 정렬), r 은 섞기.
//!    보낸 사람이 목록에 있고 c==1 이고 @r 이 아니면 보낸 사람 하나. c<0 이면 뒤집고 |c| 개.
//!
//! 수가 기본값(-1 등)인 인자는 정품 ns.a(값, 기본) 처럼 "숫자가 아니면 기본값" 으로 읽는다.
//!
//! 정품과 다른 점 (미지원/근사 — docs/lanes/c1101-sel.md):
//! - Target 이 플레이어·몹만 있다 → @e 에 아이템·화살·수레 등 다른 엔티티는 안 잡힌다.
//! - 세계(차원)는 하나만 본다 (정품 o.a(m,map): 자리 인자가 없으면 모든 세계).
//! - 모으는 순서는 플레이어 다음 몹 (정품은 세계 엔티티 목록/청크 순서) — 거리가 같을 때·@r 순서만 다르다.
//! - @r 섞기는 서버 난수 (정품 Collections.shuffle(new Random) 과 값이 다름).
//! - 보낸 사람 자리 cj: 정품 lf.c() 는 (x, y+0.5, z) 를 내리는데 여기는 넘어온 src 를 그대로 내린다.
//! - 정품 o.b 첫 줄의 권한 검사 (m.a(1, "@")) 는 옮기지 않았다 (execute 안쪽 권한 구분이 없어서).

use crate::mob::Kind;
use crate::server::Server;
use std::collections::HashMap;

/// 정품 o.c(String) 의 결과 (Map<String,String>) 와 종류 글자
#[derive(Clone, Debug, Default)]
pub struct Sel {
    pub kind: char,
    pub args: HashMap<String, String>,
}

impl Sel {
    /// 정품 o.a(map, key, def): 있으면 ns.a(값, def) (숫자가 아니면 def), 없으면 def
    pub fn int(&self, key: &str, def: i32) -> i32 {
        match self.args.get(key) {
            Some(v) => java_parse_int(v).unwrap_or(def),
            None => def,
        }
    }
    pub fn has(&self, key: &str) -> bool {
        self.args.contains_key(key)
    }
    pub fn get(&self, key: &str) -> Option<&str> {
        self.args.get(key).map(|s| s.as_str())
    }
}

/// Java Integer.parseInt: 앞의 +/- 하나, 그 뒤 10진 숫자만, int 범위
fn java_parse_int(s: &str) -> Option<i32> {
    let b = s.as_bytes();
    let digits = match b.first() {
        Some(b'+') | Some(b'-') => &b[1..],
        _ => b,
    };
    if digits.is_empty() || !digits.iter().all(|c| c.is_ascii_digit()) {
        return None;
    }
    s.parse::<i32>().ok()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// srv.players 의 번호
    Player(usize),
    /// srv.mobs.list 의 번호
    Mob(usize),
    /// ---- c1102 ---- 그 밖 엔티티 (수레·보트·아이템·떨어지는 블록) 의 eid — 정품 선택자는 pk 모두를 고른다
    Other(i32),
}

/// ---- c1102 ---- Target::Other 의 모습: (등록 이름, 자리, 상자 반너비·높이, 이름(e_), 이름표)
fn other_info(srv: &Server, eid: i32) -> Option<(&'static str, (f64, f64, f64), (f64, f64), String)> {
    if let Some(r) = crate::vehicle::with(|s| {
        if let Some(c) = s.carts.iter().find(|c| c.eid == eid && !c.removed) {
            return Some((c.type_name(), (c.x, c.y, c.z), (0.49, 0.7), c.custom_name.clone()));
        }
        s.boats.iter().find(|b| b.eid == eid && !b.removed).map(|b| ("Boat", (b.x, b.y, b.z), (0.75, 0.6), String::new()))
    }) {
        return Some(r);
    }
    if let Some(s) = crate::armorstand::get(srv, eid).filter(|s| !s.removed) {
        return Some(("ArmorStand", (s.b.pos.x, s.b.pos.y, s.b.pos.z), (s.b.width as f64 / 2.0, s.b.height as f64), s.custom_name.clone()));
    }
    if let Some(r) = crate::hanging::with(|s| {
        s.list.iter().find(|h| h.eid == eid && !h.removed).map(|h| {
            let n = match h.kind {
                crate::hanging::HKind::Painting(_) => "Painting",
                crate::hanging::HKind::Frame { .. } => "ItemFrame",
                crate::hanging::HKind::Knot => "LeashKnot",
            };
            (n, (h.x, h.y, h.z), (0.25, 0.5), String::new())
        })
    }) {
        return Some(r);
    }
    let e = srv.entities.iter().find(|e| e.eid == eid && !e.removed)?;
    let (name, hw, h) = match e.kind {
        crate::entity::Kind::Item { .. } => ("Item", 0.125, 0.25),
        crate::entity::Kind::Falling { .. } => ("FallingSand", 0.49, 0.98),
    };
    Some((name, (e.x, e.y, e.z), (hw, h), String::new()))
}

/// ---- onecmd ---- Target::Other 의 pk.aK() UUID: 거치대·떨어지는 블록·아이템은 들고 있는 값,
/// 수레·보트 등은 isrv 가 UUID 를 안 들고 있어 eid 로 만든 고정값 (미확인: 정품은 저장된 UUIDMost/Least)
fn other_uuid(srv: &Server, e: i32) -> u128 {
    if let Some(s) = srv.dims.here.stands.iter().find(|s| s.eid == e) {
        return s.uuid;
    }
    if let Some(x) = srv.entities.iter().find(|x| x.eid == e) {
        if let (Some(m), Some(l)) = (x.base.get("UUIDMost").and_then(|t| t.int()), x.base.get("UUIDLeast").and_then(|t| t.int())) {
            return ((m as u64 as u128) << 64) | l as u64 as u128;
        }
    }
    0x0c11_0200_0000_4000_8000_0000_0000_0000u128 | e as u32 as u128
}

/// Target::Other 의 yaw (pitch 는 수레·보트 서버 쪽이 늘 0)
pub(crate) fn other_yaw(srv: &Server, eid: i32) -> f32 {
    crate::vehicle::with(|s| s.carts.iter().find(|c| c.eid == eid).map(|c| c.yaw).or_else(|| s.boats.iter().find(|b| b.eid == eid).map(|b| b.yaw)))
        .or_else(|| crate::armorstand::yaw_of(srv, eid))
        .or_else(|| crate::hanging::with(|s| s.list.iter().find(|h| h.eid == eid).map(|h| (crate::hanging::horiz(h.facing) as i32 * 90) as f32)))
        .or_else(|| srv.entities.iter().find(|e| e.eid == eid).map(|e| e.yaw))
        .unwrap_or(0.0)
}

/// 고를 수 있는 그 밖 엔티티 eid 들 (수레·보트·srv.entities)
pub(crate) fn other_eids(srv: &Server) -> Vec<i32> {
    let mut v: Vec<i32> = crate::vehicle::with(|s| s.carts.iter().filter(|c| !c.removed).map(|c| c.eid).chain(s.boats.iter().filter(|b| !b.removed).map(|b| b.eid)).collect());
    v.extend(crate::hanging::with(|s| s.list.iter().filter(|h| !h.removed).map(|h| h.eid).collect::<Vec<_>>()));
    v.extend(crate::armorstand::boxes(srv).into_iter().map(|b| b.0));
    v.extend(srv.entities.iter().filter(|e| !e.removed).map(|e| e.eid));
    v
}

/// 정품 en_US.lang `entity.<이름>.name` (pk.e_() 가 di.a 로 번역하는 값)
/// StatCollector.a("entity." + id + ".name") (en_US). 표에 없는 키는 정품처럼 키 그대로 (예: entity.MinecartCommandBlock.name)
fn entity_en_name(id: &str) -> String {
    (match id {
        "Creeper" => "Creeper",
        "Skeleton" => "Skeleton",
        "Spider" => "Spider",
        "Giant" => "Giant",
        "Zombie" => "Zombie",
        "Slime" => "Slime",
        "Ghast" => "Ghast",
        "PigZombie" => "Zombie Pigman",
        "Enderman" => "Enderman",
        "Endermite" => "Endermite",
        "Silverfish" => "Silverfish",
        "CaveSpider" => "Cave Spider",
        "Blaze" => "Blaze",
        "LavaSlime" => "Magma Cube",
        "MushroomCow" => "Mooshroom",
        "Villager" => "Villager",
        "VillagerGolem" => "Iron Golem",
        "SnowMan" => "Snow Golem",
        "EnderDragon" => "Ender Dragon",
        "WitherBoss" => "Wither",
        "Witch" => "Witch",
        "Guardian" => "Guardian",
        "Pig" => "Pig",
        "Sheep" => "Sheep",
        "Cow" => "Cow",
        "Chicken" => "Chicken",
        "Squid" => "Squid",
        "Wolf" => "Wolf",
        "Ozelot" => "Ocelot",
        "Bat" => "Bat",
        "EntityHorse" => "Horse",
        "Rabbit" => "Rabbit",
        "ArmorStand" => "Armor Stand",
        "Painting" => "Painting",
        "Item" => "Item",
        "FallingSand" => "Falling Block",
        "Minecart" => "Minecart",
        "Boat" => "Boat",
                "XPOrb" => "Experience Orb",
        "SmallFireball" => "Small Fireball",
        "Fireball" => "Fireball",
        "ThrownPotion" => "Potion",
        "Arrow" => "Arrow",
        "Snowball" => "Snowball",
        "Mob" => "Mob",
        "Monster" => "Monster",
        "Cat" => "Cat",
        "horse" => "Horse",
        "donkey" => "Donkey",
        "mule" => "Mule",
        "skeletonhorse" => "Skeleton Horse",
        "zombiehorse" => "Zombie Horse",
        "KillerBunny" => "The Killer Bunny",
        "PrimedTnt" => "Block of TNT",
        "generic" => "unknown",
        _ => return format!("entity.{id}.name"),
    })
    .to_string()
}

impl Target {
    pub fn eid(self, srv: &Server) -> i32 {
        match self {
            Target::Player(i) => srv.players[i].eid,
            Target::Mob(i) => srv.mobs.list[i].eid,
            Target::Other(e) => e,
        }
    }
    pub fn pos(self, srv: &Server) -> (f64, f64, f64) {
        match self {
            Target::Player(i) => (srv.players[i].x, srv.players[i].y, srv.players[i].z),
            Target::Mob(i) => (srv.mobs.list[i].b.pos.x, srv.mobs.list[i].b.pos.y, srv.mobs.list[i].b.pos.z),
            Target::Other(e) => other_info(srv, e).map_or((0.0, 0.0, 0.0), |o| o.1),
        }
    }
    /// 정품 pk.e_(): 플레이어는 이름, 몹은 CustomName 이 있으면 그것, 없으면 entity.<종류>.name 번역
    /// ("Zombie Pigman"). 말(tp.e_)은 종류별, 길든 오셀롯(ts.e_)은 "Cat".
    pub fn name(self, srv: &Server) -> String {
        match self {
            Target::Player(i) => srv.players[i].name.clone(),
            Target::Mob(i) => {
                let m = &srv.mobs.list[i];
                if !m.custom_name.is_empty() {
                    return m.custom_name.clone();
                }
                let animal = match &m.x {
                    crate::mob::Extra::Animal(a) => Some(a),
                    _ => None,
                };
                match m.kind {
                    Kind::Horse => match animal.map_or(0, |a| a.horse_type) {
                        1 => "Donkey",
                        2 => "Mule",
                        3 => "Zombie Horse",
                        4 => "Skeleton Horse",
                        _ => "Horse",
                    }
                    .to_string(),
                    Kind::Ocelot if animal.is_some_and(|a| a.tamed) => "Cat".to_string(),
                    k => entity_en_name(k.name()).to_string(),
                }
            }
            // pk.e_(): 이름표가 있으면 그것, 없으면 entity.<등록 이름>.name
            Target::Other(e) => match other_info(srv, e) {
                Some((_, _, _, n)) if !n.is_empty() => n,
                Some((t, ..)) => entity_en_name(t).to_string(),
                None => String::new(),
            },
        }
    }
    /// 정품 pk.aK().toString(): UUID 문자열 (점수판 이름 자리 등)
    pub fn uuid_name(self, srv: &Server) -> String {
        crate::level::uuid_string(self.uuid(srv))
    }
    /// 정품 pm.b(pk) 등록 이름 (플레이어는 pm.a 에서 "Player")
    pub fn type_name(self, srv: &Server) -> &'static str {
        match self {
            Target::Player(_) => "Player",
            Target::Mob(i) => srv.mobs.list[i].kind.name(),
            Target::Other(e) => other_info(srv, e).map_or("", |o| o.0),
        }
    }
    pub fn uuid(self, srv: &Server) -> u128 {
        match self {
            Target::Player(i) => srv.players[i].uuid,
            Target::Mob(i) => srv.mobs.list[i].uuid,
            // 수레·보트·아이템은 isrv 가 UUID 를 안 들고 있다 — eid 로 만든 고정값 (미확인: 정품은 저장된 UUIDMost/Least)
            Target::Other(e) => other_uuid(srv, e),
        }
    }
    pub fn is_player(self) -> bool {
        matches!(self, Target::Player(_))
    }
    /// 정품 pk.ai() / pr.ai(): 죽지 않았고 (산 것은) 체력 > 0
    pub(crate) fn alive(self, srv: &Server) -> bool {
        match self {
            Target::Player(i) => !srv.players[i].dead && srv.players[i].health > 0.0,
            Target::Mob(i) => !srv.mobs.list[i].removed && srv.mobs.list[i].health > 0.0,
            Target::Other(e) => other_info(srv, e).is_some(),
        }
    }
    /// 엔티티 몸통 상자 (minX,minY,minZ,maxX,maxY,maxZ)
    pub(crate) fn aabb(self, srv: &Server) -> [f64; 6] {
        match self {
            Target::Player(i) => {
                let p = &srv.players[i];
                p.bb6()
            }
            Target::Mob(i) => {
                let bb = &srv.mobs.list[i].b.bb;
                [bb.min.x, bb.min.y, bb.min.z, bb.max.x, bb.max.y, bb.max.z]
            }
            Target::Other(e) => match other_info(srv, e) {
                Some((_, (x, y, z), (hw, h), _)) => [x - hw, y, z - hw, x + hw, y + h, z + hw],
                None => [0.0; 6],
            },
        }
    }
}

/// 정품 pm 등록 이름 (pm.b(String) = "Player" 이거나 이 목록에 있음)
const ENTITY_TYPES: &[&str] = &[
    "Item", "XPOrb", "ThrownEgg", "LeashKnot", "Painting", "Arrow", "Snowball", "Fireball", "SmallFireball", "ThrownEnderpearl", "EyeOfEnderSignal", "ThrownPotion",
    "ThrownExpBottle", "ItemFrame", "WitherSkull", "PrimedTnt", "FallingSand", "FireworksRocketEntity", "ArmorStand", "Boat", "MinecartRideable", "MinecartChest",
    "MinecartFurnace", "MinecartTNT", "MinecartHopper", "MinecartSpawner", "MinecartCommandBlock", "Mob", "Monster", "Creeper", "Skeleton", "Spider", "Giant", "Zombie",
    "Slime", "Ghast", "PigZombie", "Enderman", "CaveSpider", "Silverfish", "Blaze", "LavaSlime", "EnderDragon", "WitherBoss", "Bat", "Witch", "Endermite", "Guardian",
    "Pig", "Sheep", "Cow", "Chicken", "Squid", "Wolf", "MushroomCow", "SnowMan", "Ozelot", "VillagerGolem", "EntityHorse", "Rabbit", "Villager", "EnderCrystal",
];

/// 정품 pm.b(String): 대소문자 구분
/// ---- isrv12c ---- 1.12 bc.a: vi.b(nf) — nf 로 소문자·minecraft: 붙인 1.12 등록 이름 (player 포함)
pub fn valid_type(name: &str) -> bool {
    if crate::ver::current() >= crate::ver::SrvVer::V1_12_2 {
        let n = nf12(name);
        let short = n.strip_prefix("minecraft:").unwrap_or("");
        return short == "player" || crate::v1122::names::entity(short).is_some() || crate::v1122::names::MISSING.contains(&short);
    }
    name == "Player" || ENTITY_TYPES.contains(&name)
}

/// ---- isrv12c ---- nf(String): 콜론 없으면 minecraft:, 소문자
pub(crate) fn nf12(s: &str) -> String {
    let s = s.to_ascii_lowercase();
    if s.contains(':') { s } else { format!("minecraft:{s}") }
}

/// ---- isrv12c ---- 1.12 vi.a(vg, nf) isMatchingName: 대상의 1.12 등록 이름 (갈라진 종류는 저장 NBT 의 종류 칸으로)
pub(crate) fn type_name12(t: Target, srv: &Server) -> String {
    let short = match t {
        Target::Player(_) => Some("player"),
        Target::Mob(i) => crate::v1122::names::name_of_saved(&crate::mob::store::write(&srv.mobs.list[i])),
        Target::Other(_) => {
            let mut c = crate::nbt::Compound::new();
            c.set("id", crate::nbt::Tag::Str(t.type_name(srv).to_string()));
            crate::v1122::names::name_of_saved(&c)
        }
    };
    short.map(|s| format!("minecraft:{s}")).unwrap_or_default()
}

/// Java 정규식 \w (UNICODE_CHARACTER_CLASS 없음) = [a-zA-Z0-9_]
fn is_word(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

fn v17() -> bool {
    crate::ver::current() == crate::ver::SrvVer::V1_7_10
}

/// ---- iscmd ---- 1.12 서버면 선택자는 bq (cmd_sel12)
fn v12() -> bool {
    crate::ver::current() >= crate::ver::SrvVer::V1_12_2
}

/// 정품 o.a 정규식 `^@([pare])(?:\[([\w=,!-]*)\])?$`. 맞으면 (종류, 괄호 안(없으면 None))
/// 1.7.10 ad.a 는 `^@([parf])…` — @e 가 없고 @f 는 모양만 맞는다 (ad.c 가 null).
fn match_selector(s: &str) -> Option<(char, Option<&str>)> {
    let b = s.as_bytes();
    let kind_ok = |c: u8| if v17() { matches!(c, b'p' | b'a' | b'r' | b'f') } else { matches!(c, b'p' | b'a' | b'r' | b'e') };
    if b.len() < 2 || b[0] != b'@' || !kind_ok(b[1]) {
        return None;
    }
    let kind = b[1] as char;
    if b.len() == 2 {
        return Some((kind, None));
    }
    if b[2] != b'[' || b[b.len() - 1] != b']' || b.len() < 4 {
        return None;
    }
    let body = &s[3..s.len() - 1];
    if !body.bytes().all(|c| is_word(c) || matches!(c, b'=' | b',' | b'!' | b'-')) {
        return None;
    }
    Some((kind, Some(body)))
}

/// 정품 o.b(String): 선택자 모양인지 (정규식만)
pub fn is_selector(s: &str) -> bool {
    if v12() {
        return crate::cmd_sel12::is_selector(s);
    }
    match_selector(s).is_some()
}

/// `[-!]?[\w-]*` 를 pos 부터 욕심껏 읽은 끝
fn scan_value(b: &[u8], mut pos: usize) -> usize {
    if pos < b.len() && matches!(b[pos], b'-' | b'!') {
        pos += 1;
    }
    while pos < b.len() && (is_word(b[pos]) || b[pos] == b'-') {
        pos += 1;
    }
    pos
}

/// 정품 o.c(String): 인자 표
fn parse_args(body: Option<&str>) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Some(s) = body else { return map };
    let b = s.as_bytes();
    // 1) 정규식 b `\G([-!]?[\w-]*)(?:$|,)` — 이름 없는 값들 (x, y, z, r 차례)
    let mut idx = 0usize;
    let mut last_end: i64 = -1;
    let mut pos = 0usize;
    loop {
        if pos > b.len() {
            break;
        }
        // [\w-]* 는 ',' '=' 를 못 먹으므로 되짚기 없이 욕심껏 읽고 뒤를 본다.
        // 단 [-!]? 는 선택이라 '!' 다음이 안 맞으면 빈 값으로 되짚을 수 있지만 그때도 뒤가 '!' 라 실패.
        let end = scan_value(b, pos);
        let (ok, next) = if end == b.len() {
            (true, end)
        } else if b[end] == b',' {
            (true, end + 1)
        } else {
            (false, 0)
        };
        if !ok {
            break;
        }
        let key = match idx {
            0 => Some("x"),
            1 => Some("y"),
            2 => Some("z"),
            3 => Some("r"),
            _ => None,
        };
        idx += 1;
        if let Some(k) = key {
            if end > pos {
                map.insert(k.to_string(), s[pos..end].to_string());
            }
        }
        last_end = next as i64;
        if next == pos {
            // 빈 일치(문자열 끝) 다음 find 는 실패한다 (Java Matcher: 빈 일치 뒤 한 칸 건너뜀 → \G 불일치)
            break;
        }
        pos = next;
    }
    // 2) 남은 부분을 정규식 c `\G(\w+)=([-!]?[\w-]*)(?:$|,)` 로
    if last_end < b.len() as i64 {
        let start = if last_end == -1 { 0 } else { last_end as usize };
        let rest = &s[start..];
        let r = rest.as_bytes();
        let mut pos = 0usize;
        loop {
            let mut k = pos;
            while k < r.len() && is_word(r[k]) {
                k += 1;
            }
            if k == pos || k >= r.len() || r[k] != b'=' {
                break;
            }
            let vstart = k + 1;
            let vend = scan_value(r, vstart);
            let next = if vend == r.len() {
                vend
            } else if r[vend] == b',' {
                vend + 1
            } else {
                break;
            };
            map.insert(rest[pos..k].to_string(), rest[vstart..vend].to_string());
            if next == pos || next >= r.len() {
                // 끝까지 읽음 (끝에서 \w+ 는 빈 문자열에 안 맞는다)
                break;
            }
            pos = next;
        }
    }
    map
}

/// 선택자 글자 → Sel. 정품 정규식에 안 맞으면 Ok(None) (그 글자는 이름으로 다룬다).
/// Err 는 내지 않는다 (정품 o 에는 "잘못된 선택자" 오류가 없다) — 옛 호출 모양을 지키려고 Result 로 둔다.
pub fn parse(text: &str) -> Result<Option<Sel>, String> {
    if v12() {
        return crate::cmd_sel12::parse(text);
    }
    let Some((kind, body)) = match_selector(text) else { return Ok(None) };
    Ok(Some(Sel { kind, args: parse_args(body) }))
}

/// 정품 o.a(String): 선택자이고 c 가 1 이 아니면 (여러 대상일 수 있으면) true
pub fn multi(text: &str) -> bool {
    if v12() {
        return crate::cmd_sel12::multi(text);
    }
    let Some((kind, body)) = match_selector(text) else { return false };
    let sel = Sel { kind, args: parse_args(body) };
    // 1.7.10 ad.g: "a" 만 0 (그 밖 1). 1.8 은 @e 도 0 — 1.7 에는 @e 가 없어 같은 식이 된다.
    let def = if kind != 'a' && kind != 'e' { 1 } else { 0 };
    sel.int("c", def) != 1
}

/// 정품 o.b(m, map): type 이 잘못됐으면 보낼 줄 (commands.generic.entity.invalidType)
pub fn type_error(sel: &Sel) -> Option<String> {
    // 1.7.10 ad 에는 type 인자가 없다
    if v17() {
        return None;
    }
    let t = sel.get("type")?;
    let t = t.strip_prefix('!').unwrap_or(t);
    if valid_type(t) {
        None
    } else {
        // sender.a(빨강 fb) 직접
        Some(crate::cmd_tr::direct(serde_json::json!({ "translate": "commands.generic.entity.invalidType", "with": [t], "color": "red" })))
    }
}

/// 정품 o.a(int): i %= 360; 160 이상이면 -360; 음수면 +360
fn norm_angle(i: i32) -> i32 {
    let mut i = i % 360;
    if i >= 160 {
        i -= 360;
    }
    if i < 0 {
        i += 360;
    }
    i
}

/// "!" 로 시작하면 (true, 나머지)
fn negated(v: &str) -> (bool, &str) {
    match v.strip_prefix('!') {
        Some(r) => (true, r),
        None => (false, v),
    }
}

/// 정품 o.b(m, String, pk.class)
pub fn select(srv: &Server, me: Option<usize>, src: (f64, f64, f64), sel: &Sel) -> Vec<Target> {
    select_class(srv, me, src, sel, false)
}

/// `only_players` = 정품 Class 인자가 lf (EntityPlayerMP) 인 경우 — 모으는 단계에서 걸러 c 전에 뺀다
pub fn select_class(srv: &Server, me: Option<usize>, src: (f64, f64, f64), sel: &Sel, only_players: bool) -> Vec<Target> {
    if v17() {
        return select17(srv, src, sel).unwrap_or_default().into_iter().map(Target::Player).collect();
    }
    if v12() {
        return crate::cmd_sel12::select(srv, me, src, sel, only_players);
    }
    // o.b(m, map): 잘못된 type 이면 빈 목록 (줄은 호출한 쪽이 type_error 로 보낸다)
    if type_error(sel).is_some() {
        return Vec::new();
    }
    let kind = sel.kind;
    // o.b(map, cj): 자리
    let bb = crate::cmd::block_base(src);
    let ox = sel.int("x", bb.0 as i32);
    let oy = sel.int("y", bb.1 as i32);
    let oz = sel.int("z", bb.2 as i32);

    // ── 거르개들 (o.b 의 순서대로) ──
    // o.a(map, kind): type
    let type_raw = sel.get("type");
    let (tneg, tname) = match type_raw {
        Some(t) => negated(t),
        None => (false, ""),
    };
    let not_e = kind != 'e';
    let r_typed = kind == 'r' && type_raw.is_some();
    let type_ok = |t: Target| -> bool {
        if (type_raw.is_none() || kind != 'e') && !r_typed {
            // @e 가 아니면 플레이어만 (type 은 무시)
            !not_e || t.is_player()
        } else {
            // pm.a(entity, type) != neg — 등록 이름과 대소문자까지 같아야
            if crate::ver::current() >= crate::ver::SrvVer::V1_12_2 {
                return (type_name12(t, srv) == nf12(tname)) != tneg;
            }
            (t.type_name(srv) == tname) != tneg
        }
    };
    // o.b(map): lm/l (기본 -1)
    let lm = sel.int("lm", -1);
    let l = sel.int("l", -1);
    let level_ok = |t: Target| -> bool {
        if lm <= -1 && l <= -1 {
            return true;
        }
        match t {
            Target::Player(i) => {
                let lv = srv.players[i].xp_level;
                (lm <= -1 || lv >= lm) && (l <= -1 || lv <= l)
            }
            Target::Mob(_) | Target::Other(_) => false,
        }
    };
    // o.c(map): m (기본 adp.a.a = NOT_SET = -1). m=0 은 서바이벌만.
    let m = sel.int("m", -1);
    let mode_ok = |t: Target| -> bool {
        if m == -1 {
            return true;
        }
        matches!(t, Target::Player(i) if srv.players[i].mode == m)
    };
    // o.d(map): team. 산 것(pr)만, 팀이 없으면 "".
    let team_raw = sel.get("team");
    let (teamneg, team) = match team_raw {
        Some(t) => negated(t),
        None => (false, ""),
    };
    let team_ok = |t: Target| -> bool {
        if team_raw.is_none() {
            return true;
        }
        // pr.bO(): 플레이어는 이름, 다른 산 것은 UUID 문자열로 팀을 찾는다
        let key = match t {
            Target::Player(i) => srv.players[i].name.clone(),
            Target::Mob(_) => t.uuid_name(srv),
            // o.d: pr 가 아니면 team 거르개에서 빠진다
            Target::Other(_) => return false,
        };
        let own = srv.scoreboard.team_of(&key).unwrap_or("");
        (own == team) != teamneg
    };
    // o.e(map): score_<목표>[_min]. o.a(map): "score_" 뒤를 키로, ns.a(값, 1)
    let scores: Vec<(String, i32)> = sel
        .args
        .iter()
        .filter(|(k, _)| k.starts_with("score_") && k.len() > "score_".len())
        .map(|(k, v)| (k["score_".len()..].to_string(), java_parse_int(v).unwrap_or(1)))
        .collect();
    let score_ok = |t: Target| -> bool {
        for (key, want) in &scores {
            let mut obj = key.as_str();
            let mut min = false;
            if obj.ends_with("_min") && obj.len() > 4 {
                min = true;
                obj = &obj[..obj.len() - 4];
            }
            if srv.scoreboard.objective(obj).is_none() {
                return false;
            }
            // 플레이어(lf)는 e_() 이름, 아니면 UUID 문자열
            let name = match t {
                Target::Player(i) => srv.players[i].name.clone(),
                Target::Mob(_) | Target::Other(_) => t.uuid_name(srv),
            };
            let Some(sc) = srv.scoreboard.score(&name, obj).map(|s| s.value) else { return false };
            if sc < *want && min {
                return false;
            }
            if sc > *want && !min {
                return false;
            }
        }
        true
    };
    // o.f(map): name — e_() 와 대소문자까지 같아야
    let name_raw = sel.get("name");
    let (nneg, nname) = match name_raw {
        Some(t) => negated(t),
        None => (false, ""),
    };
    let name_ok = |t: Target| -> bool {
        if name_raw.is_none() {
            return true;
        }
        (t.name(srv) == nname) != nneg
    };
    // o.a(map, cj): rm/r (기본 -1). (int) pk.c(cj) = 블록 가운데까지 거리 제곱
    let rm = sel.int("rm", -1);
    let r = sel.int("r", -1);
    let dist_ok = |t: Target| -> bool {
        if rm < 0 && r < 0 {
            return true;
        }
        let (x, y, z) = t.pos(srv);
        let dx = ox as f64 + 0.5 - x;
        let dy = oy as f64 + 0.5 - y;
        let dz = oz as f64 + 0.5 - z;
        let d = (dx * dx + dy * dy + dz * dz) as i32;
        (rm < 0 || d >= rm.wrapping_mul(rm)) && (r < 0 || d <= r.wrapping_mul(r))
    };
    // o.g(map): ry/rym (yaw), rx/rxm (pitch)
    let has_ry = sel.has("rym") || sel.has("ry");
    let ry_lo = norm_angle(sel.int("rym", 0));
    let ry_hi = norm_angle(sel.int("ry", 359));
    let has_rx = sel.has("rxm") || sel.has("rx");
    let rx_lo = norm_angle(sel.int("rxm", 0));
    let rx_hi = norm_angle(sel.int("rx", 359));
    let rot_ok = |t: Target| -> bool {
        let (yaw, pitch) = match t {
            Target::Player(i) => (srv.players[i].yaw, srv.players[i].pitch),
            Target::Mob(i) => (srv.mobs.list[i].yaw, srv.mobs.list[i].pitch),
            Target::Other(e) => (other_yaw(srv, e), 0.0),
        };
        if has_ry {
            let a = norm_angle((yaw as f64).floor() as i32);
            let ok = if ry_lo > ry_hi { a >= ry_lo || a <= ry_hi } else { a >= ry_lo && a <= ry_hi };
            if !ok {
                return false;
            }
        }
        if has_rx {
            let a = norm_angle((pitch as f64).floor() as i32);
            let ok = if rx_lo > rx_hi { a >= rx_lo || a <= rx_hi } else { a >= rx_lo && a <= rx_hi };
            if !ok {
                return false;
            }
        }
        true
    };
    let preds = |t: Target| -> bool {
        (!only_players || t.is_player()) && type_ok(t) && level_ok(t) && mode_ok(t) && team_ok(t) && score_ok(t) && name_ok(t) && dist_ok(t) && rot_ok(t)
    };
    // po.a (pk.ai() 살아 있음) + 거르개
    let alive_preds = |t: Target| -> bool { t.alive(srv) && preds(t) };

    // ── 모으기: 정품 o.a(map, class, preds, kind, world, cj) ──
    let players: Vec<Target> = srv.players.iter().enumerate().filter(|(_, p)| p.joined).map(|(i, _)| Target::Player(i)).collect();
    let mobs: Vec<Target> = if only_players {
        Vec::new()
    } else {
        srv.mobs.list.iter().enumerate().filter(|(_, m)| !m.removed).map(|(i, _)| Target::Mob(i)).chain(other_eids(srv).into_iter().map(Target::Other)).collect()
    };
    let all = || players.iter().chain(mobs.iter()).copied();
    // world.j.size() < world.f.size() / 16 — 플레이어 수 대 불러온 엔티티 수.
    // 근사: 불러온 엔티티 = 플레이어 + 몹 + srv.entities (아이템 등). 화살·번개 등 다른 목록은 안 센다.
    let loaded = players.len() + srv.mobs.list.iter().filter(|m| !m.removed).count() + srv.entities.len();
    let few_players = players.len() < loaded / 16;
    // aug.b(aug) intersectsWith (양쪽 엄격)
    let intersects = |t: Target, b: [f64; 6]| -> bool {
        let e = t.aabb(srv);
        e[3] > b[0] && e[0] < b[3] && e[4] > b[1] && e[1] < b[4] && e[5] > b[2] && e[2] < b[5]
    };
    let mut out: Vec<Target> = Vec::new();
    if sel.has("dx") || sel.has("dy") || sel.has("dz") {
        let (dx, dy, dz) = (sel.int("dx", 0), sel.int("dy", 0), sel.int("dz", 0));
        // o.a(cj, dx, dy, dz)
        let b = [
            (ox + if dx < 0 { dx } else { 0 }) as f64,
            (oy + if dy < 0 { dy } else { 0 }) as f64,
            (oz + if dz < 0 { dz } else { 0 }) as f64,
            (ox + if dx < 0 { 0 } else { dx } + 1) as f64,
            (oy + if dy < 0 { 0 } else { dy } + 1) as f64,
            (oz + if dz < 0 { 0 } else { dz } + 1) as f64,
        ];
        if not_e && few_players && !r_typed {
            // 플레이어 발 자리(점)가 상자 안: s>=a && t>=b && u>=c && s<d && t<e && u<f
            for t in players.iter().copied() {
                let (x, y, z) = t.pos(srv);
                let inside = !(x < b[0] || y < b[1] || z < b[2]) && !(x >= b[3]) && !(y >= b[4]) && !(z >= b[5]);
                if alive_preds(t) && inside {
                    out.push(t);
                }
            }
        } else {
            out.extend(all().filter(|&t| intersects(t, b) && alive_preds(t)));
        }
    } else if r >= 0 {
        let b = [(ox - r) as f64, (oy - r) as f64, (oz - r) as f64, (ox + r + 1) as f64, (oy + r + 1) as f64, (oz + r + 1) as f64];
        if not_e && few_players && !r_typed {
            out.extend(players.iter().copied().filter(|&t| alive_preds(t)));
        } else {
            out.extend(all().filter(|&t| intersects(t, b) && alive_preds(t)));
        }
    } else if kind == 'a' {
        // @a 는 po.a(살아 있음) 없이 — 죽은 플레이어도 잡힌다
        out.extend(players.iter().copied().filter(|&t| preds(t)));
    } else if kind != 'p' && (kind != 'r' || r_typed) {
        out.extend(all().filter(|&t| alive_preds(t)));
    } else {
        out.extend(players.iter().copied().filter(|&t| alive_preds(t)));
    }

    // ── o.a(list, map, sender, class, kind, cj): 정렬·개수 ──
    let count = sel.int("c", if kind != 'a' && kind != 'e' { 1 } else { 0 });
    if kind == 'p' || kind == 'a' || kind == 'e' {
        // pk.b(cj) = cj.c(x,y,z): 블록 모서리(+0.5 없음)까지 거리 제곱. Collections.sort 는 안정 정렬.
        let corner = |t: Target| {
            let (x, y, z) = t.pos(srv);
            let dx = ox as f64 - x;
            let dy = oy as f64 - y;
            let dz = oz as f64 - z;
            dx * dx + dy * dy + dz * dz
        };
        out.sort_by(|a, b| corner(*a).partial_cmp(&corner(*b)).unwrap_or(std::cmp::Ordering::Equal));
    } else if kind == 'r' {
        // Collections.shuffle — 서버 난수로 섞는다 (정품 Random 과 값이 같지 않음)
        let mut seed = 0x9E3779B97F4A7C15u64 ^ (srv.tick.wrapping_mul(6364136223846793005));
        for i in (1..out.len()).rev() {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let j = (seed % (i as u64 + 1)) as usize;
            out.swap(i, j);
        }
    }
    // m.f() 보낸 엔티티 (플레이어만 다룬다)
    if count == 1 && kind != 'r' {
        if let Some(i) = me {
            let t = Target::Player(i);
            if out.contains(&t) {
                out = vec![t];
            }
        }
    }
    if count != 0 {
        if count < 0 {
            out.reverse();
        }
        let n = (count.unsigned_abs() as usize).min(out.len());
        out.truncate(n);
    }
    out
}

/// 1.7.10 ad.c(ac, String) → oi.a(r, rm, r, c, m, lm, l, scores, name, team, world): 플레이어만.
/// None = ad.c 가 null 을 돌려주는 경우 (@f).
pub fn select17(srv: &Server, src: (f64, f64, f64), sel: &Sel) -> Option<Vec<usize>> {
    let kind = sel.kind;
    if kind != 'p' && kind != 'a' && kind != 'r' {
        return None;
    }
    // ad.c..f: rm=0, r=0, lm=0, l=Integer.MAX_VALUE, c = "a" 면 0 아니면 1, m = ahk.a(NOT_SET).a() = -1
    let rm = sel.int("rm", 0);
    let r = sel.int("r", 0);
    let lm = sel.int("lm", 0);
    let l = sel.int("l", i32::MAX);
    let m = sel.int("m", -1);
    let c = sel.int("c", if kind == 'a' { 0 } else { 1 });
    // var11 = sender.f_() (플레이어: qh.c(s), qh.c(t+0.5), qh.c(u); 서버: 0,0,0) — x/y/z 로 바꿔 쓴다
    let bb = crate::cmd::block_base(src);
    let pos = (sel.int("x", bb.0 as i32), sel.int("y", bb.1 as i32), sel.int("z", bb.2 as i32));
    // x/y/z/r/rm 중 하나라도 있으면 보낸 쪽 세계만 (var16). isrv 는 서버 하나가 세계 하나라 늘 같다.
    let name = sel.get("name");
    let team = sel.get("team");
    let scores: Vec<(String, i32)> = sel
        .args
        .iter()
        .filter(|(k, _)| k.starts_with("score_") && k.len() > "score_".len())
        .map(|(k, v)| (k["score_".len()..].to_string(), java_parse_int(v).unwrap_or(1)))
        .collect();
    // ── oi.a ──
    let count = if kind == 'r' { 0 } else { c };
    let reverse = count < 0;
    let (nneg, nname) = match name {
        Some(n) => negated(n),
        None => (false, ""),
    };
    let (tneg, tname) = match team {
        Some(t) => negated(t),
        None => (false, ""),
    };
    let rm2 = rm.wrapping_mul(rm);
    let r2 = r.wrapping_mul(r);
    let count_abs = count.wrapping_abs();
    // r.e(r): int 좌표 사이 거리 제곱을 float 로
    let dist = |q: (i32, i32, i32)| -> f32 {
        let dx = (pos.0.wrapping_sub(q.0)) as f32;
        let dy = (pos.1.wrapping_sub(q.1)) as f32;
        let dz = (pos.2.wrapping_sub(q.2)) as f32;
        dx * dx + dy * dy + dz * dz
    };
    let mut out: Vec<usize> = Vec::new();
    for (i, p) in srv.players.iter().enumerate() {
        if !p.joined {
            continue;
        }
        // var9 == null || neg != name.equalsIgnoreCase(b_())
        if name.is_some() && nneg == nname.eq_ignore_ascii_case(&p.name) {
            continue;
        }
        if team.is_some() {
            let own = srv.scoreboard.team_of(&p.name).unwrap_or("");
            if tneg == tname.eq_ignore_ascii_case(own) {
                continue;
            }
        }
        if rm > 0 || r > 0 {
            // 플레이어 f_() = (qh.c(s), qh.c(t + 0.5), qh.c(u))
            let q = ((p.x).floor() as i32, (p.y + 0.5).floor() as i32, (p.z).floor() as i32);
            let d = dist(q);
            if (rm > 0 && d < rm2 as f32) || (r > 0 && d > r2 as f32) {
                continue;
            }
        }
        // oi.a(yz, Map): 목표가 없으면 false. 점수가 없으면 bac.a(name, obj) 가 0 으로 만든다.
        let score_ok = scores.iter().all(|(key, want)| {
            let (min, obj) = if key.ends_with("_min") && key.len() > 4 { (true, &key[..key.len() - 4]) } else { (false, key.as_str()) };
            if srv.scoreboard.objective(obj).is_none() {
                return false;
            }
            let v = srv.scoreboard.score(&p.name, obj).map(|s| s.value).unwrap_or(0);
            !(v < *want && min) && !(v > *want && !min)
        });
        if !score_ok {
            continue;
        }
        let lv = p.xp_level;
        if (m == -1 || m == p.mode) && (lm <= 0 || lv >= lm) && lv <= l {
            out.push(i);
        }
    }
    // Collections.sort(ln(pos)): mw.e(x,y,z) 실수 거리 제곱 (+0.5 없음), 안정 정렬
    let d = |i: usize| {
        let p = &srv.players[i];
        let (dx, dy, dz) = (p.x - pos.0 as f64, p.y - pos.1 as f64, p.z - pos.2 as f64);
        dx * dx + dy * dy + dz * dz
    };
    out.sort_by(|a, b| d(*a).partial_cmp(&d(*b)).unwrap_or(std::cmp::Ordering::Equal));
    if reverse {
        out.reverse();
    }
    if count_abs > 0 {
        out.truncate(count_abs as usize);
    }
    if kind == 'r' {
        // Collections.shuffle — 서버 난수로 섞는다 (정품 Random 과 값이 같지 않음, 미확인)
        let mut seed = 0x9E3779B97F4A7C15u64 ^ (srv.tick.wrapping_mul(6364136223846793005));
        for i in (1..out.len()).rev() {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let j = (seed % (i as u64 + 1)) as usize;
            out.swap(i, j);
        }
        // subList(0, min(c, size)) — c 가 음수면 정품은 예외 (명령 실패). 여기서는 빈 목록.
        let n = if c < 0 { 0 } else { (c as usize).min(out.len()) };
        out.truncate(n);
    }
    Some(out)
}

/// 정품 UUID.fromString (Java 8): '-' 로 나눈 5 조각, 각 조각 16진 Long
pub fn uuid_parse(s: &str) -> Option<u128> {
    let parts: Vec<&str> = s.split('-').collect();
    if parts.len() != 5 {
        return None;
    }
    let mut v = [0u64; 5];
    for (i, p) in parts.iter().enumerate() {
        let (neg, h) = match p.strip_prefix('-') {
            Some(h) => (true, h),
            None => (false, p.strip_prefix('+').unwrap_or(p)),
        };
        if h.is_empty() {
            return None;
        }
        let n = i64::from_str_radix(h, 16).ok()?;
        v[i] = (if neg { -n } else { n }) as u64;
    }
    let msb = ((v[0] & 0xFFFF_FFFF) << 32) | ((v[1] & 0xFFFF) << 16) | (v[2] & 0xFFFF);
    let lsb = ((v[3] & 0xFFFF) << 48) | (v[4] & 0xFFFF_FFFF_FFFF);
    Some(((msb as u128) << 64) | lsb as u128)
}

fn player_by_uuid(srv: &Server, u: u128) -> Option<usize> {
    srv.players.iter().position(|p| p.joined && p.uuid == u)
}

/// 플레이어만 (명령의 <player> 자리). 선택자면 여러 명 (정품 o.b(m, s, lf.class)),
/// 아니면 정품 i.a(m, String) 차례: UUID → 이름 (대소문자 무시).
pub fn players(srv: &Server, me: Option<usize>, src: (f64, f64, f64), text: &str) -> Result<Vec<usize>, String> {
    if let Some(sel) = parse(text)? {
        let mut out = Vec::new();
        for t in select_class(srv, me, src, &sel, true) {
            if let Target::Player(i) = t {
                out.push(i);
            }
        }
        Ok(out)
    } else {
        if let Some(i) = uuid_parse(text).and_then(|u| player_by_uuid(srv, u)) {
            return Ok(vec![i]);
        }
        Ok(srv.players.iter().position(|p| p.name.eq_ignore_ascii_case(text)).into_iter().collect())
    }
}

/// 정품 i.a(sender, text) 한 명. 선택자는 정확히 한 명일 때만 (o.a(m,String)).
pub fn one_player(srv: &Server, me: Option<usize>, src: (f64, f64, f64), text: &str) -> Result<usize, String> {
    if let Some(sel) = parse(text)? {
        let v = select_class(srv, me, src, &sel, true);
        if v.len() == 1 {
            if let Target::Player(i) = v[0] {
                return Ok(i);
            }
        }
    }
    if let Some(i) = uuid_parse(text).and_then(|u| player_by_uuid(srv, u)) {
        return Ok(i);
    }
    match srv.players.iter().position(|p| p.name.eq_ignore_ascii_case(text)) {
        Some(i) => Ok(i),
        None => Err(crate::cmd_tr::player_not_found_named(text)),
    }
}

/// 정품 i.a(m, String, pk.class): 선택자 한 개 → 플레이어 이름 → UUID(엔티티 → 플레이어).
pub fn one_entity(srv: &Server, me: Option<usize>, src: (f64, f64, f64), text: &str) -> Result<Target, String> {
    if let Some(sel) = parse(text)? {
        let v = select(srv, me, src, &sel);
        if v.len() == 1 {
            return Ok(v[0]);
        }
    }
    if let Some(i) = srv.players.iter().position(|p| p.name.eq_ignore_ascii_case(text)) {
        return Ok(Target::Player(i));
    }
    if let Some(u) = uuid_parse(text) {
        if let Some(i) = srv.mobs.list.iter().position(|m| m.uuid == u && !m.removed) {
            return Ok(Target::Mob(i));
        }
        if let Some(i) = player_by_uuid(srv, u) {
            return Ok(Target::Player(i));
        }
        // ---- onecmd ---- 선택자를 펼친 UUID 가 거치대·수레·아이템 등이면 (j.a 가 @e 를 pk.aK() 문자열로 바꿔 넣는다)
        if let Some(e) = other_eids(srv).into_iter().find(|&e| other_uuid(srv, e) == u) {
            return Ok(Target::Other(e));
        }
    }
    // i.a(m,String,Class): UUID 모양이 아니면 commands.generic.entity.invalidUuid, 맞는데 없으면 notFound
    Err(crate::cmd_tr::entity_err(text))
}

/// 정품 각 명령의 k.b(String[] args, int i) (isUsernameIndex). 명령 이름은 별칭을 푼 뒤의 이름.
pub fn user_index(cmd: &str, a: &[&str], i: usize) -> bool {
    if v17() {
        return user_index17(cmd, a, i);
    }
    if v12() {
        return crate::cmd_sel12::user_index(cmd, a, i);
    }
    match cmd {
        // ab ac ad aj am ap aq bh bn bq bs t z
        "enchant" | "entitydata" | "execute" | "give" | "kill" | "tell" | "msg" | "w" | "tellraw" | "spawnpoint" | "tp" | "testfor" | "title" | "clear" | "effect" => i == 0,
        // ae ah av
        "xp" | "gamemode" | "playsound" => i == 1,
        // p
        "achievement" => i == 2,
        // ax bk
        "replaceitem" | "stats" => !a.is_empty() && a[0] == "entity" && i == 1,
        // bc
        "scoreboard" => {
            if !a[0].eq_ignore_ascii_case("players") {
                if a[0].eq_ignore_ascii_case("teams") {
                    i == 2
                } else {
                    false
                }
            } else if a.len() > 1 && a[1].eq_ignore_ascii_case("operation") {
                i == 2 || i == 5
            } else {
                i == 2
            }
        }
        _ => false,
    }
}

/// 1.7.10 각 명령의 a(String[], int). kill(aw) 은 인자를 안 받아 false, 1.8 에만 있는 명령은 has_command 가 막는다.
fn user_index17(cmd: &str, a: &[&str], i: usize) -> bool {
    match cmd {
        // am ao ai at az ba bp by bv
        "effect" | "enchant" | "clear" | "give" | "tell" | "msg" | "w" | "tellraw" | "spawnpoint" | "testfor" | "tp" => i == 0,
        // ap ar bf
        "xp" | "gamemode" | "playsound" => i == 1,
        // ae
        "achievement" => i == 2,
        // bk: players → 2, teams → 2 또는 3 (operation 은 1.7 에 없다)
        "scoreboard" => {
            if a[0].eq_ignore_ascii_case("players") {
                i == 2
            } else if a[0].eq_ignore_ascii_case("teams") {
                i == 2 || i == 3
            } else {
                false
            }
        }
        _ => false,
    }
}

/// 정품 j.a(k, String[]): 선택자로 펼칠 자리 — 첫 번째로 isUsernameIndex 이고 o.a(글자) 인 곳
pub fn expand_index(cmd: &str, a: &[&str]) -> Option<usize> {
    (0..a.len()).find(|&i| user_index(cmd, a, i) && multi(a[i]))
}

/// 정품 CommandHandler j.a(m, String) 의 선택자 펼치기:
/// 대상 목록을 구해 AFFECTED_ENTITIES 를 적고, 그 자리를 대상의 UUID 로 바꿔 가며 명령을 다시 부른다.
/// 성공한 실행 수를 SUCCESS_COUNT 로 남긴다. 펼칠 자리가 없으면 None.
pub fn expand(
    srv: &mut Server,
    me: Option<usize>,
    src: (f64, f64, f64),
    args: &[&str],
    body: &mut dyn FnMut(&mut Server, &str) -> Vec<String>,
) -> Option<Vec<String>> {
    let cmd = args.first()?.to_ascii_lowercase();
    let a = &args[1..];
    // ---- iscmd ---- 1.12.2 j.a → bq.a(String) 가 이름 자리 선택자를 읽다가 모르는 키면 selector_argument 를 던진다 (본체 전)
    if v12() {
        for (i, t) in a.iter().enumerate() {
            if user_index(&cmd, a, i) && crate::cmd_sel12::is_selector(t) {
                if let Err(e) = crate::cmd_sel12::parse(t) {
                    return Some(vec![e]);
                }
                break;
            }
        }
    }
    let idx = expand_index(&cmd, a)?;
    let sel = parse(a[idx]).ok().flatten()?;
    let mut out = Vec::new();
    // o.b(m, map): 잘못된 type → 줄 하나 보내고 빈 목록
    if let Some(msg) = type_error(&sel) {
        out.push(msg);
    }
    if v17() {
        // 1.7.10 z.a(ac, String): ad.c 의 플레이어마다 그 자리를 b_() (이름) 로 바꿔 부른다.
        // @f 는 ad.c 가 null → for 문에서 NPE → commands.generic.exception (빨강)
        let Some(list) = select17(srv, src, &sel) else {
            out.push(crate::cmd_tr::err("commands.generic.exception", &[]));
            return Some(out);
        };
        let names: Vec<String> = list.iter().map(|&i| srv.players[i].name.clone()).collect();
        for n in &names {
            let mut parts: Vec<&str> = args.to_vec();
            parts[idx + 1] = n.as_str();
            let line = parts.join(" ");
            out.extend(body(srv, &line));
        }
        return Some(out);
    }
    let list = select(srv, me, src, &sel);
    let uuids: Vec<String> = list.iter().map(|t| t.uuid_name(srv)).collect();
    crate::cmd::set_count(srv, 1, uuids.len() as i32);
    // ---- iscmd ---- 1.12.2 bj.a: 빈 목록이면 en("commands.generic.selector.notFound", 글자) (1.8 j.a 는 그냥 0 번)
    if v12() && uuids.is_empty() {
        out.push(crate::cmd_tr::err("commands.generic.selector.notFound", &[crate::cmd_tr::s(a[idx])]));
        return Some(out);
    }
    let mut ok = 0;
    for u in &uuids {
        let mut parts: Vec<&str> = args.to_vec();
        parts[idx + 1] = u.as_str();
        let line = parts.join(" ");
        let lines = body(srv, &line);
        if !crate::cmd::failed(&lines) {
            ok += 1;
        }
        out.extend(lines);
    }
    // 안쪽 명령(execute 등)이 지운 경우 펼치기 전에 적은 값을 되살린다 (본체가 덮어쓴 값은 그대로)
    if !srv.stat_set[1] {
        crate::cmd::set_count(srv, 1, uuids.len() as i32);
    }
    crate::cmd::set_success(srv, ok);
    Some(out)
}

#[cfg(test)]
#[path = "cmd_sel_tests.rs"]
mod tests;
