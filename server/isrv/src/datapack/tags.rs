//! ---- isdpack ---- 태그 (정품 1.16.5 aeo TagLoader · ael Tag(.a Builder · c/f 원소 필수/선택 · h/g 태그 필수/선택) · aem TagCollection ·
//! aes? TagManager(blocks·items·fluids·entity_types) · vw ServerFunctionLibrary 의 tags/functions · rd ClientboundUpdateTagsPacket).
//!
//! 읽기 (aeo.a(ach)): `tags/<종류>/**.json` 을 모든 팩에서 아래부터 — 같은 이름이면 한 빌더에 차례로 더하고 `"replace": true` 면 앞 것을 지운다.
//! 값: `"이름"`·`"#태그"`·`{"id": …, "required": false}` (1.16.2+). 풀기 (aeo.a(Map)): 다 풀릴 때까지 돌며 참조가 모두 있는 것부터,
//! 끝내 못 푼 것은 "Couldn't load {종류} tag {이름} as it is missing following references: …" 를 찍고 버린다. 값 순서 = 넣은 차례(ImmutableSet).
//! 내장 vanilla 팩의 블록·아이템·유체·엔티티 태그 = 정품 1.16.5 서버가 보낸 태그 패킷(data/tags1165.bin)을 이름으로 되돌린 것.

use std::collections::HashMap;
use std::sync::OnceLock;

pub const KINDS: [&str; 5] = ["blocks", "items", "fluids", "entity_types", "functions"];

const BLOCKS_JSON: &str = include_str!("../../../../data/blocks1165.json");
const ITEMS_JSON: &str = include_str!("../../../../data/items1165.json");
const TAGS_BIN: &[u8] = include_bytes!("../../../../data/tags1165.bin");
/// 1.16.5 registries fluid 순서
pub const FLUIDS: [&str; 5] = ["minecraft:empty", "minecraft:flowing_water", "minecraft:water", "minecraft:flowing_lava", "minecraft:lava"];

/// 1.16.5 레지스트리 이름표 (블록: 이름·첫 상태·상태 수, 아이템·엔티티: 번호 순)
pub struct Regs {
    pub blocks: Vec<(String, u32, u32)>,
    pub block_ix: HashMap<String, usize>,
    pub items: Vec<String>,
    pub item_ix: HashMap<String, usize>,
    pub ents: Vec<String>,
    pub ent_ix: HashMap<String, usize>,
}

pub fn regs() -> &'static Regs {
    static R: OnceLock<Regs> = OnceLock::new();
    R.get_or_init(|| {
        let b: serde_json::Value = serde_json::from_str(BLOCKS_JSON).expect("blocks1165.json");
        let blocks: Vec<(String, u32, u32)> = b["blocks"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|r| (r[0].as_str().unwrap_or("").to_string(), r[1].as_u64().unwrap_or(0) as u32, r[2].as_u64().unwrap_or(0) as u32))
            .collect();
        let v: serde_json::Value = serde_json::from_str(ITEMS_JSON).expect("items1165.json");
        let ns = |s: &str| if s.contains(':') { s.to_string() } else { format!("minecraft:{s}") };
        let items: Vec<String> = v["item_names"].as_array().into_iter().flatten().map(|s| ns(s.as_str().unwrap_or(""))).collect();
        let ents: Vec<String> = v["entity_names"].as_array().into_iter().flatten().map(|s| ns(s.as_str().unwrap_or(""))).collect();
        let block_ix = blocks.iter().enumerate().map(|(i, b)| (b.0.clone(), i)).collect();
        let item_ix = items.iter().enumerate().map(|(i, n)| (n.clone(), i)).collect();
        let ent_ix = ents.iter().enumerate().map(|(i, n)| (n.clone(), i)).collect();
        Regs { blocks, block_ix, items, item_ix, ents, ent_ix }
    })
}

impl Regs {
    /// 1.16 상태 번호 → 블록 레지스트리 번호
    pub fn block_of_state(&self, s: u32) -> Option<usize> {
        let i = self.blocks.partition_point(|b| b.1 <= s);
        (i > 0 && s < self.blocks[i - 1].1 + self.blocks[i - 1].2).then(|| i - 1)
    }
    /// 그 종류 레지스트리에 이름이 있나 (태그 원소 찾기 — 정품 레지스트리 getOptional)
    pub fn has(&self, kind: &str, name: &str) -> bool {
        match kind {
            "blocks" => self.block_ix.contains_key(name),
            "items" => self.item_ix.contains_key(name),
            "fluids" => FLUIDS.contains(&name),
            "entity_types" => self.ent_ix.contains_key(name),
            _ => false,
        }
    }
    fn id(&self, kind: usize, name: &str) -> Option<usize> {
        match kind {
            0 => self.block_ix.get(name).copied(),
            1 => self.item_ix.get(name).copied(),
            2 => FLUIDS.iter().position(|f| *f == name),
            3 => self.ent_ix.get(name).copied(),
            _ => None,
        }
    }
    fn name(&self, kind: usize, id: usize) -> Option<&str> {
        match kind {
            0 => self.blocks.get(id).map(|b| b.0.as_str()),
            1 => self.items.get(id).map(|s| s.as_str()),
            2 => FLUIDS.get(id).copied(),
            3 => self.ents.get(id).map(|s| s.as_str()),
            _ => None,
        }
    }
}

/// 정품 1.16.5 태그 패킷(tags1165.bin)을 되돌린 vanilla 태그: 종류(0..4) → [(이름, 값 이름들)] (패킷 순서)
pub fn vanilla() -> &'static [Vec<(String, Vec<String>)>; 4] {
    static V: OnceLock<[Vec<(String, Vec<String>)>; 4]> = OnceLock::new();
    V.get_or_init(|| {
        let r = regs();
        let mut b = crate::proto::Buf::new(TAGS_BIN);
        let mut out: [Vec<(String, Vec<String>)>; 4] = Default::default();
        for (k, slot) in out.iter_mut().enumerate() {
            let n = b.varint().unwrap_or(0);
            for _ in 0..n {
                let name = b.string(32767).unwrap_or_default();
                let c = b.varint().unwrap_or(0);
                let vals = (0..c).filter_map(|_| b.varint().ok()).filter_map(|i| r.name(k, i as usize).map(str::to_string)).collect();
                slot.push((name, vals));
            }
        }
        out
    })
}

/// 내장 vanilla 팩의 `tags/<종류>/<경로>.json` 파일 이름들 (minecraft 이름공간)
pub fn vanilla_list(dir: &str) -> Vec<String> {
    // ---- isflat ---- 1.16 새 블록 전리품·새 아이템/새 작업대 조합법 (data/flat1165pack.json — 정품 jar 의 그 json 들)
    if dir.starts_with("recipes") || dir.starts_with("loot_tables") {
        return crate::flat::pack_list(dir);
    }
    let Some(k) = KINDS[..4].iter().position(|k| dir == format!("tags/{k}")) else { return vec![] };
    vanilla()[k].iter().filter_map(|(n, _)| n.strip_prefix("minecraft:").map(|p| format!("{dir}/{p}.json"))).collect()
}

/// 내장 vanilla 팩 파일 내용 (정품 jar 의 태그 json 과 같은 뜻 — `{"replace":false,"values":[…]}`)
pub fn vanilla_file(path: &str) -> Option<Vec<u8>> {
    if let Some(v) = crate::flat::pack_file(path) {
        return Some(v);
    }
    let rest = path.strip_prefix("tags/")?;
    let (kind, p) = rest.split_once('/')?;
    let k = KINDS[..4].iter().position(|x| *x == kind)?;
    let name = format!("minecraft:{}", p.strip_suffix(".json")?);
    let (_, vals) = vanilla()[k].iter().find(|(n, _)| *n == name)?;
    Some(serde_json::to_vec(&serde_json::json!({"replace": false, "values": vals})).unwrap_or_default())
}

#[derive(Clone, Debug, PartialEq)]
pub struct Ent {
    pub id: String,
    pub tag: bool,
    pub required: bool,
    /// 어느 팩에서 (ael.b 의 source — 오류 글용)
    pub from: String,
}

/// ael.a Builder (태그 이름 하나)
#[derive(Default, Clone)]
pub struct Builder {
    pub ents: Vec<Ent>,
}

/// vk 읽기: 콜론 없으면 minecraft (vk.a(String) — 이름공간·경로 글자가 틀리면 예외)
pub fn res(s: &str) -> Result<String, String> {
    let (ns, p) = match s.split_once(':') {
        Some((a, b)) => (if a.is_empty() { "minecraft" } else { a }, b),
        None => ("minecraft", s),
    };
    if !super::res::valid_ns(ns) {
        return Err(format!("Non [a-z0-9_.-] character in namespace of location: {ns}:{p}"));
    }
    if !super::res::valid_path(p) {
        return Err(format!("Non [a-z0-9/._-] character in path of location: {ns}:{p}"));
    }
    Ok(format!("{ns}:{p}"))
}

impl Builder {
    /// ael.a.a(JsonObject, String): values 를 읽고 replace 면 앞 것 비우고 더함
    pub fn add_json(&mut self, j: &serde_json::Value, from: &str) -> Result<(), String> {
        let vals = j.get("values").and_then(|v| v.as_array()).ok_or("Missing values, expected to find a JsonArray")?;
        let mut add = Vec::new();
        for v in vals {
            let (s, required) = match v {
                serde_json::Value::String(s) => (s.clone(), true),
                serde_json::Value::Object(o) => {
                    let s = o.get("id").and_then(|x| x.as_str()).ok_or("Missing id, expected to find a string")?.to_string();
                    let r = match o.get("required") {
                        None => true,
                        Some(serde_json::Value::Bool(b)) => *b,
                        Some(_) => return Err("Expected required to be a Boolean".into()),
                    };
                    (s, r)
                }
                _ => return Err("Expected id to be a string".into()),
            };
            let (tag, body) = match s.strip_prefix('#') {
                Some(b) => (true, b),
                None => (false, s.as_str()),
            };
            add.push(Ent { id: res(body)?, tag, required, from: from.to_string() });
        }
        let replace = match j.get("replace") {
            None => false,
            Some(serde_json::Value::Bool(b)) => *b,
            Some(_) => return Err("Expected replace to be a Boolean".into()),
        };
        if replace {
            self.ents.clear();
        }
        self.ents.extend(add);
        Ok(())
    }
}

/// 풀린 태그 한 종류 (aem): 이름 → 값 (넣은 차례, 겹침 없음)
#[derive(Default, Clone, Debug)]
pub struct Set {
    pub map: HashMap<String, Vec<String>>,
}

/// aeo.a(Map) — 참조가 다 있는 것부터 되풀이해 푼다. `has` = 그 원소가 레지스트리(함수면 함수 표)에 있나
pub fn resolve(kind: &str, b: HashMap<String, Builder>, has: &dyn Fn(&str) -> bool) -> Set {
    let mut done: HashMap<String, Vec<String>> = HashMap::new();
    let mut left: Vec<(String, Builder)> = b.into_iter().collect();
    left.sort_by(|a, b| a.0.cmp(&b.0));
    loop {
        let mut progress = false;
        let mut still = Vec::new();
        for (name, bl) in left {
            let mut vals: Vec<String> = Vec::new();
            let mut ok = true;
            for e in &bl.ents {
                if e.tag {
                    match done.get(&e.id) {
                        Some(v) => {
                            for x in v {
                                if !vals.contains(x) {
                                    vals.push(x.clone());
                                }
                            }
                        }
                        None if e.required => {
                            ok = false;
                            break;
                        }
                        None => {}
                    }
                } else if has(&e.id) {
                    if !vals.contains(&e.id) {
                        vals.push(e.id.clone());
                    }
                } else if e.required {
                    ok = false;
                    break;
                }
            }
            if ok {
                done.insert(name, vals);
                progress = true;
            } else {
                still.push((name, bl));
            }
        }
        left = still;
        if !progress || left.is_empty() {
            break;
        }
    }
    let label = match kind {
        "blocks" => "block",
        "items" => "item",
        "fluids" => "fluid",
        "entity_types" => "entity_type",
        _ => "function",
    };
    for (name, bl) in &left {
        // ael.a.b(Function, Function): 못 찾은 원소만 — "이름 (from 팩)" / 태그 "#이름", 선택이면 끝에 ?
        let miss: Vec<String> = bl
            .ents
            .iter()
            .filter(|e| if e.tag { !done.contains_key(&e.id) && e.required } else { !has(&e.id) && e.required })
            .map(|e| format!("{}{} (from {})", if e.tag { "#" } else { "" }, e.id, e.from))
            .collect();
        eprintln!("[isrv] Couldn't load {label} tag {name} as it is missing following references: {}", miss.join(","));
    }
    Set { map: done }
}

/// 풀린 다섯 종류
#[derive(Default, Clone, Debug)]
pub struct Tags {
    pub sets: [Set; 5],
}

impl Tags {
    pub fn get(&self, kind: &str, name: &str) -> Option<&[String]> {
        let k = KINDS.iter().position(|x| *x == kind)?;
        self.sets[k].map.get(name).map(|v| v.as_slice())
    }
    pub fn names(&self, kind: &str) -> Vec<String> {
        let Some(k) = KINDS.iter().position(|x| *x == kind) else { return vec![] };
        let mut v: Vec<String> = self.sets[k].map.keys().cloned().collect();
        v.sort();
        v
    }

    /// rd ClientboundUpdateTagsPacket 본문 (id 빼고): aet TagContainer.serializeToNetwork — blocks·items·fluids·entity_types,
    /// 종류마다 varint 수 + (이름, varint 수, varint 번호…). 정품은 HashMap 순서 — 여기선 vanilla 패킷 순서 다음 새 것 이름순 (클라는 순서를 안 본다)
    pub fn packet(&self) -> Vec<u8> {
        let r = regs();
        let mut o = crate::proto::Out(Vec::new());
        for k in 0..4 {
            let set = &self.sets[k].map;
            let mut order: Vec<&String> = vanilla()[k].iter().map(|(n, _)| n).filter(|n| set.contains_key(*n)).collect();
            let mut extra: Vec<&String> = set.keys().filter(|n| !vanilla()[k].iter().any(|(v, _)| v == *n)).collect();
            extra.sort();
            order.extend(extra);
            o.varint(order.len() as i32);
            for n in order {
                let ids: Vec<usize> = set[n].iter().filter_map(|x| r.id(k, x)).collect();
                o.string(n).varint(ids.len() as i32);
                for i in ids {
                    o.varint(i as i32);
                }
            }
        }
        o.0
    }

    /// 1.8 본문 블록 (id<<4|meta) 이 블록 태그에 드나 — 1.16 상태로 바꿔(v1165 평탄화 표) 그 블록 이름으로 본다
    pub fn block_has(&self, tag: &str, raw18: u16) -> bool {
        let Some(v) = self.get("blocks", tag) else { return false };
        let name = block_name16(raw18);
        name.is_some_and(|n| v.iter().any(|x| x == n))
    }

    /// 1.12 본문 아이템 (번호, 손상값) 이 아이템 태그에 드나 (v1165 아이템 표로 1.16 이름)
    pub fn item_has(&self, tag: &str, id: i16, damage: i16) -> bool {
        let Some(v) = self.get("items", tag) else { return false };
        item_name16(id, damage).is_some_and(|n| v.iter().any(|x| x == n))
    }

    pub fn entity_has(&self, tag: &str, name16: &str) -> bool {
        self.get("entity_types", tag).is_some_and(|v| v.iter().any(|x| x == name16))
    }
}

/// 1.8 본문 블록 → 1.16 블록 이름 ("minecraft:oak_log")
pub fn block_name16(raw18: u16) -> Option<&'static str> {
    let r = regs();
    let s = crate::v1165::tables::state16(raw18);
    if s == 0 && raw18 >> 4 != 0 {
        return None;
    }
    r.block_of_state(s).map(|i| r.blocks[i].0.as_str())
}

/// 1.12 본문 아이템 → 1.16 아이템 이름
pub fn item_name16(id: i16, damage: i16) -> Option<&'static str> {
    let n = crate::v1165::tables::item16(id, damage)?;
    regs().items.get(n as usize).map(|s| s.as_str())
}

/// 1.16 아이템 이름 → 1.12 본문 (번호, 손상값). 1.13+ 새 아이템은 None
pub fn item_from16(name: &str) -> Option<(i16, i16)> {
    let n = *regs().item_ix.get(name)?;
    crate::v1165::tables::item12(n as i32)
}

/// 1.16 블록 이름 → 그 블록의 1.8 본문 상태들 (id<<4|meta). 1.8 에 없는 블록이면 빈 목록
pub fn block_states18(name: &str) -> Vec<u16> {
    let r = regs();
    let Some(&i) = r.block_ix.get(name) else { return vec![] };
    let (_, f, c) = r.blocks[i];
    let out: Vec<u16> = (0u16..4096)
        .filter(|&raw| {
            let s = crate::v1165::tables::state16(raw);
            s >= f && s < f + c && (s != 0 || raw >> 4 == 0)
        })
        .collect();
    out
}

/// isrv 몹 종류 → 1.16 엔티티 종류 이름 (1.12 번호 → items1165 의 entities 표). 1.8 의 하위 종류(엘더 가디언·위더 스켈레톤 …)는 미확인 — 바탕 종류로
pub fn entity_name16(k: crate::mob::Kind) -> Option<&'static str> {
    // ---- mob1165 ---- 1.16 새 몹은 등록 이름 그대로
    if let crate::mob::Kind::M16(n) = k {
        return Some(n.save_id());
    }
    let n = crate::v1165::tables::ent16_of12(k.net_id() as i32)?;
    regs().ents.get(n as usize).map(|s| s.as_str())
}
