//! 1.16.5 블록 상태 번호 (0..17111, 정품 Block.BLOCK_STATE_REGISTRY 차례) — 표는 states_gen.rs (tools/wg1165/gen_states.py).
//! 생성기 안에서는 1.16 상태 번호(u16)로 일하고, 서버에 넘길 때 isrv 의 flat::up 으로 서버 번호 + 보존 칸으로 바꾼다.

use super::json::J;
use super::states_gen::{BLOCKS, FLAGS, MATERIALS, TAGS};
use std::collections::HashMap;
use std::sync::OnceLock;

pub type S = u16;

struct Tab {
    by_name: HashMap<&'static str, u16>,
    tags: HashMap<&'static str, Vec<bool>>,
    mat_of: Vec<&'static str>,
}

fn tab() -> &'static Tab {
    static T: OnceLock<Tab> = OnceLock::new();
    T.get_or_init(|| {
        let by_name = BLOCKS.iter().enumerate().map(|(i, b)| (b.0, i as u16)).collect();
        let mut tags = HashMap::new();
        for (n, ids) in TAGS {
            let mut v = vec![false; BLOCKS.len()];
            for &i in ids.iter() {
                v[i as usize] = true;
            }
            tags.insert(*n, v);
        }
        let mat_of = BLOCKS.iter().map(|b| MATERIALS[b.4 as usize]).collect();
        Tab { by_name, tags, mat_of }
    })
}

/// 블록 번호 (BLOCKS 색인)
pub fn block_index(name: &str) -> Option<u16> {
    let n = name.strip_prefix("minecraft:").unwrap_or(name);
    tab().by_name.get(n).copied()
}

/// 상태의 블록 번호
pub fn block_of(s: S) -> u16 {
    let i = BLOCKS.partition_point(|b| b.1 <= s);
    (i - 1) as u16
}
pub fn block_name(s: S) -> &'static str {
    BLOCKS[block_of(s) as usize].0
}
/// 블록 기본 상태
pub fn default_of(block: u16) -> S {
    let b = &BLOCKS[block as usize];
    b.1 + b.2
}
/// 이름(+속성) → 상태. 모르는 이름은 공기
pub fn state(name: &str, props: &[(&str, &str)]) -> S {
    let Some(bi) = block_index(name) else { return 0 };
    let mut s = default_of(bi);
    for (k, v) in props {
        s = with(s, k, v);
    }
    s
}
/// 기본 상태 (이름만)
pub fn st(name: &str) -> S {
    state(name, &[])
}
/// {"Name": …, "Properties": {…}}
pub fn from_json(j: &J) -> S {
    let Some(bi) = block_index(j.get("Name").s()) else { return 0 };
    let mut s = default_of(bi);
    for (k, v) in j.get("Properties").obj() {
        s = with(s, k, v.s());
    }
    s
}

fn layout(s: S) -> (u16, u16, &'static [(&'static str, &'static [&'static str])]) {
    let b = &BLOCKS[block_of(s) as usize];
    (b.1, s - b.1, b.3)
}

/// 속성 값
pub fn prop(s: S, name: &str) -> Option<&'static str> {
    let (_, mut off, props) = layout(s);
    let mut stride: u16 = props.iter().map(|p| p.1.len() as u16).product();
    for (k, vs) in props {
        stride /= vs.len() as u16;
        let idx = off / stride;
        off %= stride;
        if *k == name {
            return Some(vs[idx as usize]);
        }
    }
    None
}
pub fn has_prop(s: S, name: &str) -> bool {
    layout(s).2.iter().any(|p| p.0 == name)
}
/// 속성 바꾼 상태 (없는 속성·값이면 그대로)
pub fn with(s: S, name: &str, value: &str) -> S {
    let (first, off, props) = layout(s);
    let mut stride: u16 = props.iter().map(|p| p.1.len() as u16).product();
    let mut rem = off;
    for (k, vs) in props {
        stride /= vs.len() as u16;
        let idx = rem / stride;
        rem %= stride;
        if *k == name {
            if let Some(ni) = vs.iter().position(|v| *v == value) {
                return first + off - idx * stride + ni as u16 * stride;
            }
            return s;
        }
    }
    s
}
pub fn with_i(s: S, name: &str, v: i32) -> S {
    with(s, name, &v.to_string())
}
pub fn with_b(s: S, name: &str, v: bool) -> S {
    with(s, name, if v { "true" } else { "false" })
}
pub fn prop_i(s: S, name: &str) -> i32 {
    prop(s, name).and_then(|v| v.parse().ok()).unwrap_or(0)
}

/// 같은 블록인가
pub fn is(s: S, name: &str) -> bool {
    block_name(s) == name.strip_prefix("minecraft:").unwrap_or(name)
}
pub fn in_tag(s: S, tag: &str) -> bool {
    tab().tags.get(tag).is_some_and(|v| v[block_of(s) as usize])
}

#[inline]
fn fl(s: S) -> u32 {
    FLAGS[s as usize]
}
pub fn is_air(s: S) -> bool {
    fl(s) & 1 != 0
}
pub fn can_occlude(s: S) -> bool {
    fl(s) & 2 != 0
}
pub fn solid_render(s: S) -> bool {
    fl(s) & 4 != 0
}
pub fn face_sturdy_up(s: S) -> bool {
    fl(s) & 8 != 0
}
pub fn full_collision(s: S) -> bool {
    fl(s) & 16 != 0
}
pub fn light_block(s: S) -> u32 {
    (fl(s) >> 5) & 15
}
/// 유체: 0 없음 1 물 2 용암
pub fn fluid(s: S) -> u32 {
    (fl(s) >> 9) & 3
}
pub fn fluid_amount(s: S) -> u32 {
    (fl(s) >> 11) & 15
}
pub fn fluid_source(s: S) -> bool {
    fl(s) & (1 << 15) != 0
}
pub fn mat_liquid(s: S) -> bool {
    fl(s) & (1 << 16) != 0
}
pub fn mat_solid(s: S) -> bool {
    fl(s) & (1 << 17) != 0
}
pub fn blocks_motion(s: S) -> bool {
    fl(s) & (1 << 18) != 0
}
pub fn mat_replaceable(s: S) -> bool {
    fl(s) & (1 << 19) != 0
}
/// 재질 필드 이름 (cva: a AIR · I STONE · j WATER · l LAVA · E LEAVES · y WOOD · t GRASS · s DIRT · v SAND …)
pub fn mat(s: S) -> &'static str {
    tab().mat_of[block_of(s) as usize]
}
/// 물(원천 아니어도) 유체 칸
pub fn is_water(s: S) -> bool {
    fluid(s) == 1
}
pub fn is_lava(s: S) -> bool {
    fluid(s) == 2
}

/// 자주 쓰는 상태 (처음 부를 때 계산)
pub struct Common {
    pub air: S,
    pub cave_air: S,
    pub stone: S,
    pub water: S,
    pub lava: S,
    pub bedrock: S,
    pub dirt: S,
    pub grass: S,
    pub sand: S,
    pub gravel: S,
    pub ice: S,
    pub packed_ice: S,
    pub snow: S,
    pub snow_block: S,
    pub netherrack: S,
    pub obsidian: S,
    pub magma: S,
}

pub fn c() -> &'static Common {
    static C: OnceLock<Common> = OnceLock::new();
    C.get_or_init(|| Common {
        air: st("air"),
        cave_air: st("cave_air"),
        stone: st("stone"),
        water: st("water"),
        lava: st("lava"),
        bedrock: st("bedrock"),
        dirt: st("dirt"),
        grass: st("grass_block"),
        sand: st("sand"),
        gravel: st("gravel"),
        ice: st("ice"),
        packed_ice: st("packed_ice"),
        snow: st("snow"),
        snow_block: st("snow_block"),
        netherrack: st("netherrack"),
        obsidian: st("obsidian"),
        magma: st("magma_block"),
    })
}

/// 태그 블록 번호 (정품 Tag.getValues 차례 — getRandomElement 용)
pub fn tag_list(tag: &str) -> &'static [u16] {
    let t = tag.strip_prefix("minecraft:").unwrap_or(tag);
    TAGS.iter().find(|(n, _)| *n == t).map(|(_, v)| *v).unwrap_or(&[])
}
/// ael.a(Random) getRandomElement → 그 블록 기본 상태
pub fn tag_random(tag: &str, r: &mut super::noise::WRand) -> S {
    let l = tag_list(tag);
    default_of(l[r.next_int(l.len() as i32) as usize])
}

/// 상태 수 (0..COUNT)
pub const COUNT: usize = 17112;

/// "이름[속성=값,…]" (속성 이름 차례로 정렬 — 정품 region 팔레트와 맞추는 비교 도구용)
pub fn describe(s: S) -> String {
    let (_, _, props) = layout(s);
    let mut kv: Vec<(&str, &str)> = props.iter().map(|p| (p.0, prop(s, p.0).unwrap_or(""))).collect();
    kv.sort();
    let name = block_name(s);
    if kv.is_empty() {
        format!("minecraft:{name}")
    } else {
        let p: Vec<String> = kv.iter().map(|(k, v)| format!("{k}={v}")).collect();
        format!("minecraft:{name}[{}]", p.join(","))
    }
}
