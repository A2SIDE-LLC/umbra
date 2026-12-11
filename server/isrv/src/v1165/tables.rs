//! 1.16.5 번호표 — 클라 레인(v1165)이 정품에서 뽑아 둔 data 파일을 **거꾸로** 쓴다 (서버는 1.8.9/1.12 → 1.16 방향).
//! - 블록 상태: `data/blocks1165down.json` (tools/gen_blocks1165down.py — 정품 1.13 평탄화 BlockStateData `agz` 의 옛 번호 → 1.13 상태,
//!   reports/blocks.json 의 1.16 상태 번호). 블록 레지스트리 번호는 `data/blocks1165.json` 의 `blocks`(이름, 첫 상태, 상태 수) 순서.
//! - 아이템·엔티티: `data/items1165.json` (정품 DataFixer 1.12 → 1.16 결과, 클라 src/ver/v1165/items.rs 와 같은 표)
//! - 소리·입자: `data/sounds1165.txt`·`particles1165.txt` (레지스트리 순서 = 번호)
//! - 접속 코덱: `data/codec1165.nbt` (정품 1.16.5 서버가 Login(px) 에 싣는 RegistryHolder NBT — 차원 종류·바이옴. 빌드 서버 정품 서버에서 받아 둠)

use std::collections::HashMap;
use std::sync::OnceLock;

const DOWN_JSON: &str = include_str!("../../../../data/blocks1165down.json");
const BLOCKS_JSON: &str = include_str!("../../../../data/blocks1165.json");
const ITEMS_JSON: &str = include_str!("../../../../data/items1165.json");
const SOUNDS16: &str = include_str!("../../../../data/sounds1165.txt");
const SOUNDS12: &str = include_str!("../../../../data/sounds1122.txt");
const PARTICLES16: &str = include_str!("../../../../data/particles1165.txt");
pub const CODEC: &[u8] = include_bytes!("../../../../data/codec1165.nbt");

struct Blocks {
    /// 옛 번호(id<<4|meta, 0..4096) → 1.16 상태
    down: Vec<u32>,
    /// 1.16 상태 → 블록 레지스트리 번호
    reg_of: Vec<u16>,
    /// 1.16 상태 → 옛 번호 (클라 표 — 받은 블록 상태를 1.8 로)
    up: Vec<u16>,
}

fn blocks() -> &'static Blocks {
    static T: OnceLock<Blocks> = OnceLock::new();
    T.get_or_init(|| {
        let d: serde_json::Value = serde_json::from_str(DOWN_JSON).expect("blocks1165down.json");
        let down: Vec<u32> = d["down"].as_array().map(|a| a.iter().map(|x| x.as_u64().unwrap_or(0) as u32).collect()).unwrap_or_default();
        let b: serde_json::Value = serde_json::from_str(BLOCKS_JSON).expect("blocks1165.json");
        let n = b["states"].as_u64().unwrap_or(0) as usize;
        let mut reg_of = vec![0u16; n];
        for (i, r) in b["blocks"].as_array().into_iter().flatten().enumerate() {
            let (f, c) = (r[1].as_u64().unwrap_or(0) as usize, r[2].as_u64().unwrap_or(0) as usize);
            for s in f..(f + c).min(n) {
                reg_of[s] = i as u16;
            }
        }
        let up: Vec<u16> = b["raw"].as_array().map(|a| a.iter().map(|x| x.as_u64().unwrap_or(0) as u16).collect()).unwrap_or_default();
        Blocks { down, reg_of, up }
    })
}

/// 1.8/1.12 꼴 `id<<4|meta` → 1.16 전역 상태 번호. 표에 없는 번호는 0(공기).
/// ---- content1165 ---- 모드 v5 블록(1024..3072)은 정품 상태 끝 뒤 ([`super::v5map`]) — 우리 클라만 그린다
#[inline]
pub fn state16(raw: u16) -> u32 {
    // ---- isflat ---- 1.16.5 모드 확장 블록 (3072<<4..) → 1.16 상태 그대로 (flat/mod.rs)
    if raw >= crate::flat::EXT_RAW_FIRST {
        return crate::flat::down(raw).unwrap_or(0);
    }
    if let Some(s) = super::v5map::state_down(raw) {
        return s;
    }
    let s = blocks().down.get(raw as usize).copied().unwrap_or(0);
    // ---- fin1165 ---- 1.12 담장(139:0·1) 짝은 BlockStateData 표대로 up=false·옆 none — 정품은 놓을 때·불러올 때 WallBlock.updateShape 로
    // 고치는데(홀로 선 담장 = shouldRaisePost → up=true, 전수 대조 cobblestone_wall#3), Umbra 는 1.8 세계라 기둥 없는 투명 담장이 됐다.
    // 옆 연결은 1.8 세계에 없으니 홀로 선 꼴(up=true)로 — 이어진 담장 줄의 up=false 는 미완.
    // ---- gui1165 ---- 229 = 보라 셜커 상자 (BlockStateData 표는 1.13 고치기대로 무색 shulker_box) — 같은 facing 의 purple_shulker_box 상태로
    if raw >> 4 == 229 {
        if let (Some(w), Some(p)) = (state_of("minecraft:shulker_box"), state_of("minecraft:purple_shulker_box")) {
            if (w..w + 6).contains(&s) {
                return s - w + p;
            }
        }
    }
    if raw >> 4 == 139 && raw & 15 < 2 {
        return s.saturating_sub(6);
    }
    // ---- fin1165 ---- 잎 (18·161): 1.8 메타 4 = decayable false (ItemLeaves 가 붙임) → 1.16 persistent=true. 표(BlockStateData)는 속성을
    // 버려 늘 persistent=false 였다 — 정품 LeavesFix 꼴: 순번 (distance-1)*2 + (persistent ? 0 : 1) 이라 한 칸 앞
    if matches!(raw >> 4, 18 | 161) && raw & 4 != 0 && crate::flat::props_of(s).is_some_and(|(_, p)| p.iter().any(|(k, v)| *k == "persistent" && *v == "false")) {
        return s - 1;
    }
    s
}

/// ---- s1165b ---- 1.16 블록 이름 → 첫 상태 번호 (data/blocks1165.json `blocks`)
pub fn state_of(name: &str) -> Option<u32> {
    static M: OnceLock<HashMap<String, u32>> = OnceLock::new();
    M.get_or_init(|| {
        let b: serde_json::Value = serde_json::from_str(BLOCKS_JSON).expect("blocks1165.json");
        b["blocks"].as_array().into_iter().flatten().filter_map(|r| Some((r[0].as_str()?.to_string(), r[1].as_u64()? as u32))).collect()
    })
    .get(name)
    .copied()
}

/// 1.12 Block.getStateId 꼴 (id + meta<<12) → 1.16 상태
pub fn state16_of_12(v: i32) -> u32 {
    let id = v & 0xFFF;
    let meta = (v >> 12) & 15;
    // ---- blk1165 ---- 1.16 새 블록 (확장 id 3072.. 도 12비트에 든다): 부서짐 효과 2001 이 data 0(공기)이라 입자·소리가 없었다
    if crate::flat::is_ext_id(id as u16) {
        return crate::flat::state16(((id << 4) | meta) as u16);
    }
    // ---- content1165 ---- 모드 v5 블록 (12비트 id 에 든다)
    if id > 255 && !super::v5map::is_block(id as u16) {
        return 0;
    }
    state16(((id << 4) | meta) as u16)
}

/// 1.8 블록 id → 1.16 블록 레지스트리 번호 (BlockEvent 의 블록)
pub fn block_reg16(id: i32) -> i32 {
    // ---- content1165 ---- 모드 v5 블록 → 정품 레지스트리 끝 뒤
    if let Some(r) = u16::try_from(id).ok().and_then(super::v5map::block_down) {
        return r;
    }
    if !(0..256).contains(&id) {
        return 0;
    }
    let s = state16((id << 4) as u16) as usize;
    blocks().reg_of.get(s).copied().unwrap_or(0) as i32
}

/// ---- raid1165 ---- 1.16 상태 → 그 블록의 1.16 등록 번호 (BlockEvent 0x0A — 확장 블록 종 등)
pub fn block_reg_of_state(s: u32) -> i32 {
    if let Some(r) = super::v5map::state_up(s).and_then(|r| super::v5map::block_down(r >> 4)) {
        return r; // ---- content1165 ----
    }
    blocks().reg_of.get(s as usize).copied().unwrap_or(0) as i32
}

/// 1.16 상태 → 1.8 꼴 (받은 상태가 들어올 일은 거의 없다 — 진단·시험용)
pub fn state_up(s: u32) -> u16 {
    if let Some(r) = super::v5map::state_up(s) {
        return r; // ---- content1165 ----
    }
    blocks().up.get(s as usize).copied().unwrap_or(0)
}

struct Items {
    to16: HashMap<(i16, i16), i32>,
    to16_any: HashMap<i16, i32>,
    to12: Vec<Option<(i16, i16)>>,
    names: Vec<String>,
    /// 1.12 몹/물체 이름·번호 → 1.16 엔티티 종류 번호
    ent_by12: HashMap<i32, i32>,
    ent_names: Vec<String>,
}

fn items() -> &'static Items {
    static T: OnceLock<Items> = OnceLock::new();
    T.get_or_init(|| {
        let v: serde_json::Value = serde_json::from_str(ITEMS_JSON).expect("items1165.json");
        let names: Vec<String> = v["item_names"].as_array().into_iter().flatten().map(|s| s.as_str().unwrap_or("").to_string()).collect();
        let ent_names: Vec<String> = v["entity_names"].as_array().into_iter().flatten().map(|s| s.as_str().unwrap_or("").to_string()).collect();
        let mut to16 = HashMap::new();
        let mut to16_any = HashMap::new();
        let mut to12 = vec![None; names.len()];
        for e in v["items"].as_array().into_iter().flatten() {
            let (id, meta, n16) = (e[0].as_i64().unwrap_or(0) as i16, e[1].as_i64().unwrap_or(0) as i16, e[2].as_i64().unwrap_or(-1) as i32);
            if n16 < 0 {
                continue;
            }
            to16.insert((id, meta), n16);
            to16_any.entry(id).or_insert(n16);
            if let Some(s) = to12.get_mut(n16 as usize) {
                if s.is_none() {
                    *s = Some((id, meta));
                }
            }
        }
        let mut ent_by12 = HashMap::new();
        for e in v["entities"].as_array().into_iter().flatten() {
            let (id, n16) = (e[0].as_i64().unwrap_or(0) as i32, e[2].as_i64().unwrap_or(-1) as i32);
            if n16 >= 0 {
                ent_by12.insert(id, n16);
            }
        }
        // ---- gui1165 ---- 1.12 229 = purple_shulker_box (Umbra 세계). 정품 DataFixer 짝(229 → shulker_box)을 보라로 돌리고, 무색은 확장 아이템 (flat)
        if let (Some(p), Some(w)) = (names.iter().position(|n| n == "purple_shulker_box"), names.iter().position(|n| n == "shulker_box")) {
            for m in 0..16 {
                if to16.get(&(229, m)) == Some(&(w as i32)) {
                    to16.insert((229, m), p as i32);
                }
            }
            to16_any.insert(229, p as i32);
            to12[p] = Some((229, 0));
            to12[w] = None;
        }
        Items { to16, to16_any, to12, names, ent_by12, ent_names }
    })
}

/// (1.12 아이템 번호, 메타) → 1.16 아이템 번호. 메타가 손상값인 것은 메타 0 의 짝
pub fn item16(id: i16, meta: i16) -> Option<i32> {
    // ---- isflat ---- 확장 아이템 (3800..)
    if let Some(n) = crate::flat::item16(id as i32) {
        return Some(n);
    }
    // ---- content1165 ---- 모드 v5 아이템·블록 아이템·모드 몹 알 → 정품 아이템 끝 뒤 (v5map)
    if let Some(n) = super::v5map::item_down(id, meta) {
        return Some(n);
    }
    // ---- fin1165 ---- item12 의 짝이 하나뿐이면 그 1.16 아이템으로 되돌린다 (껍질 나무 (17,12..)→oak_wood 가 to16_any 로 oak_log 가 되던 것 —
    // shino 제보 105: 크리에이티브·창 클릭으로 받은 1.16 아이템이 서버에서 다른 아이템이 되어 다르게 놓이고 핫바 그림이 바뀜)
    if let Some(&n) = rev12().get(&(id, meta)) {
        return Some(n);
    }
    let t = items();
    t.to16.get(&(id, meta)).or_else(|| t.to16_any.get(&id)).copied()
}

/// item12 의 역 (짝이 겹치지 않는 것만)
fn rev12() -> &'static std::collections::HashMap<(i16, i16), i32> {
    use std::sync::OnceLock;
    static R: OnceLock<std::collections::HashMap<(i16, i16), i32>> = OnceLock::new();
    R.get_or_init(|| {
        let t = items();
        let mut m: std::collections::HashMap<(i16, i16), Vec<i32>> = Default::default();
        for i in 0..t.to12.len() as i32 {
            if let Some(p) = item12(i) {
                m.entry(p).or_default().push(i);
            }
        }
        m.into_iter().filter(|(_, v)| v.len() == 1).map(|(k, v)| (k, v[0])).collect()
    })
}

/// 1.16 아이템 번호 → (1.12 번호, 메타). 1.13+ 새 아이템은 None (1.8.9 본문 서버가 모름)
pub fn item12(id16: i32) -> Option<(i16, i16)> {
    if let Some(v) = super::v5map::item_up(id16) {
        return Some(v); // ---- content1165 ----
    }
    // ---- isflat ---- 1.13+ 새 아이템 → 확장 번호, 클라 표에 빠진 짝 고침. 와이어 스레드는 버전이 1.8.9 라 on() 을 보지 않는다 —
    // 1.16.5 모드가 아닌 서버는 확장 번호 아이템을 모르니(block::item 이 None) 받는 쪽에서 버린다
    items().to12.get(usize::try_from(id16).ok()?).copied().flatten().or_else(|| crate::flat::item_up(id16))
}

/// ---- fin1165 ---- 1.16 아이템 이름("minecraft:" 있어도 됨) → 서버 아이템 (id, 메타). 정품 Registry.ITEM 전부
pub fn item12_named(name: &str) -> Option<(i16, i16)> {
    let n = name.strip_prefix("minecraft:").unwrap_or(name);
    let i = items().names.iter().position(|x| x == n)?;
    item12(i as i32)
}

/// 1.16 아이템 이름 → 1.16 등록 번호
pub fn items_named16(name: &str) -> Option<i32> {
    let n = name.strip_prefix("minecraft:").unwrap_or(name);
    items().names.iter().position(|x| x == n).map(|i| i as i32)
}

pub fn item_name16(id16: i32) -> Option<&'static str> {
    items().names.get(usize::try_from(id16).ok()?).map(|s| s.as_str())
}

/// 1.12 EntityList 번호(몹·물체 이름 번호 vi) → 1.16 엔티티 종류 번호
pub fn ent16_of12(n12: i32) -> Option<i32> {
    // ---- mob1165 ---- 서버 안 200.. = 1.16 새 몹 (mob/m16.rs) → 등록 이름으로
    if let Some(n) = crate::mob::m16::from_net(n12) {
        return ent16(n.name());
    }
    items().ent_by12.get(&n12).copied()
}

/// 1.16 엔티티 종류 이름 → 번호 (registries entity_type 순서)
pub fn ent16(name: &str) -> Option<i32> {
    items().ent_names.iter().position(|n| n == name).map(|i| i as i32)
}

/// 1.12 SpawnObject 종류(+ data) → 1.16 엔티티 이름 (클라 obj_kind12 의 반대)
pub fn obj_name16(t: u8, data: i32) -> Option<&'static str> {
    Some(match t {
        1 => "boat",
        2 => "item",
        3 => "area_effect_cloud",
        10 => match data {
            1 => "chest_minecart",
            2 => "furnace_minecart",
            3 => "tnt_minecart",
            4 => "spawner_minecart",
            5 => "hopper_minecart",
            6 => "command_block_minecart",
            _ => "minecart",
        },
        50 => "tnt",
        51 => "end_crystal",
        60 => "arrow",
        61 => "snowball",
        62 => "egg",
        63 => "fireball",
        64 => "small_fireball",
        65 => "ender_pearl",
        66 => "wither_skull",
        67 => "shulker_bullet",
        68 => "llama_spit",
        70 => "falling_block",
        71 => "item_frame",
        72 => "eye_of_ender",
        73 => "potion",
        75 => "experience_bottle",
        76 => "firework_rocket",
        77 => "leash_knot",
        78 => "armor_stand",
        79 => "evoker_fangs",
        90 => "fishing_bobber",
        91 => "spectral_arrow",
        93 => "dragon_fireball",
        // ---- mob1165 ---- 서버 안 94 = 삼지창 (bow.rs Arrow.trident, 드라운드만 — 1.12 에는 없는 번호)
        94 => "trident",
        _ => return None,
    })
}

/// 1.12 소리 이름 → 1.16 이름 (1.13 「평탄화」 때 바뀐 SoundEvents 이름: 정품 1.16.5 adq 등록 이름과 대조 — 시험 `sounds_all_found`)
pub fn sound_rename(n: &str) -> Option<String> {
    const EX: [(&str, &str); 5] = [
        ("entity.polar_bear.baby_ambient", "entity.polar_bear.ambient_baby"),
        ("entity.villager.trading", "entity.villager.trade"),
        ("entity.zombie.attack_door_wood", "entity.zombie.attack_wooden_door"),
        ("entity.zombie.break_door_wood", "entity.zombie.break_wooden_door"),
        ("music.nether", "music.nether.nether_wastes"),
    ];
    const PRE: [(&str, &str); 35] = [
        ("block.cloth.", "block.wool."),
        ("block.enderchest.", "block.ender_chest."),
        ("block.metal_pressureplate.", "block.metal_pressure_plate."),
        ("block.note.", "block.note_block."),
        ("block.slime.", "block.slime_block."),
        ("block.stone_pressureplate.", "block.stone_pressure_plate."),
        ("block.waterlily.", "block.lily_pad."),
        ("block.wood_button.", "block.wooden_button."),
        ("block.wood_pressureplate.", "block.wooden_pressure_plate."),
        ("entity.armorstand.", "entity.armor_stand."),
        ("entity.bobber.", "entity.fishing_bobber."),
        ("entity.enderdragon_fireball.", "entity.dragon_fireball."),
        ("entity.enderdragon.", "entity.ender_dragon."),
        ("entity.endereye.", "entity.ender_eye."),
        ("entity.endermen.", "entity.enderman."),
        ("entity.enderpearl.", "entity.ender_pearl."),
        ("entity.evocation_fangs.", "entity.evoker_fangs."),
        ("entity.evocation_illager.", "entity.evoker."),
        ("entity.firework.", "entity.firework_rocket."),
        ("entity.illusion_illager.", "entity.illusioner."),
        ("entity.irongolem.", "entity.iron_golem."),
        ("entity.itemframe.", "entity.item_frame."),
        ("entity.leashknot.", "entity.leash_knot."),
        ("entity.lightning.", "entity.lightning_bolt."),
        ("entity.lingeringpotion.", "entity.lingering_potion."),
        ("entity.magmacube.", "entity.magma_cube."),
        ("entity.parrot.imitate.enderdragon", "entity.parrot.imitate.ender_dragon"),
        ("entity.parrot.imitate.evocation_illager", "entity.parrot.imitate.evoker"),
        ("entity.parrot.imitate.illusion_illager", "entity.parrot.imitate.illusioner"),
        ("entity.parrot.imitate.magmacube", "entity.parrot.imitate.magma_cube"),
        ("entity.parrot.imitate.vindication_illager", "entity.parrot.imitate.vindicator"),
        ("entity.snowman.", "entity.snow_golem."),
        ("entity.vindication_illager.", "entity.vindicator."),
        ("entity.zombie_pig.", "entity.zombified_piglin."),
        ("record.", "music_disc."),
    ];
    if let Some((_, b)) = EX.iter().find(|e| e.0 == n) {
        return Some(b.to_string());
    }
    for (pre, last) in [("entity.small_magmacube.", "entity.magma_cube."), ("entity.small_slime.", "entity.slime.")] {
        if let Some(r) = n.strip_prefix(pre) {
            return Some(format!("{last}{r}_small"));
        }
    }
    PRE.iter().find_map(|(p, q)| n.strip_prefix(p).map(|r| format!("{q}{r}")))
}

fn sounds16() -> &'static HashMap<&'static str, i32> {
    static T: OnceLock<HashMap<&'static str, i32>> = OnceLock::new();
    T.get_or_init(|| SOUNDS16.lines().enumerate().map(|(i, l)| (l.trim(), i as i32)).collect())
}

/// 1.16 소리 이름 → 번호
pub fn sound16(name: &str) -> Option<i32> {
    sounds16().get(name.strip_prefix("minecraft:").unwrap_or(name)).copied()
}

/// 1.12 소리 번호 → 1.16 번호 (이름 그대로 있으면 그것, 아니면 바뀐 이름)
pub fn sound16_of12(id12: i32) -> Option<i32> {
    let n = SOUNDS12.lines().nth(usize::try_from(id12).ok()?)?.trim();
    sound16(n).or_else(|| sound16(&sound_rename(n)?))
}

/// 1.12 소리 이름 → 1.16 이름 (CustomSound 용 — 모르는 이름은 그대로)
pub fn sound_name16(n12: &str) -> String {
    let n = n12.strip_prefix("minecraft:").unwrap_or(n12);
    if sound16(n).is_some() {
        return n.to_string();
    }
    sound_rename(n).unwrap_or_else(|| n.to_string())
}

/// 1.16 입자 이름 → 번호
pub fn particle16(name: &str) -> Option<i32> {
    PARTICLES16.lines().position(|l| l.trim() == name).map(|i| i as i32)
}

/// 1.8.9/1.12 EnumParticleTypes 번호 → 1.16 입자 이름 (클라 fx::engine 의 반대 + 1.13 에 없어진 것은 가까운 것)
pub fn particle_name16(id: i32) -> Option<&'static str> {
    Some(match id {
        0 => "poof",
        1 => "explosion",
        2 => "explosion_emitter",
        3 => "firework",
        4 => "bubble",
        5 => "splash",
        6 => "fishing",
        7 | 8 => "underwater",
        9 => "crit",
        10 => "enchanted_hit",
        11 => "smoke",
        12 => "large_smoke",
        13 => "effect",
        14 => "instant_effect",
        15 => "entity_effect",
        16 => "ambient_entity_effect",
        17 => "witch",
        18 => "dripping_water",
        19 => "dripping_lava",
        20 => "angry_villager",
        21 => "happy_villager",
        22 => "mycelium",
        23 => "note",
        24 => "portal",
        25 => "enchant",
        26 => "flame",
        27 => "lava",
        29 => "cloud",
        30 => "dust",
        31 | 32 => "item_snowball",
        33 => "item_slime",
        34 => "heart",
        35 => "barrier",
        36 => "item",
        37 | 38 => "block",
        39 => "rain",
        41 => "elder_guardian",
        42 => "dragon_breath",
        43 => "end_rod",
        44 => "damage_indicator",
        45 => "sweep_attack",
        46 => "falling_dust",
        47 => "totem_of_undying",
        48 => "spit",
        _ => return None, // 28 footstep · 40 take: 1.13 에 없어짐
    })
}

/// ---- raid1165 ---- 정품 1.16.5 AttributeMap 은 인스턴스를 처음 getInstance 할 때 만들고 (만들 때 dirty),
/// ServerEntity.sendPairingData 는 그때 있는 syncable 인스턴스만 보낸다. 실측(tools/raid1165/attrs.sh, 71 종 틱 차례):
/// - 생길 때 이미 있는 것 = 아래 목록 → 짝짓기 0x58 에 · 첫 틱 sendChanges 에서 같은 것 한 번 더 (dirty)
///   좀비·좀비 주민·좀비 피글린·허스크·드라운드·피글린 = 이동 속도 · 슬라임 = 최대 체력·이동 속도 · 마그마 = + armor 크기×3 ·
///   말 = armor 0 (updateContainerEquipment) · 늑대 = 최대 체력 (setTame)
/// - 나머지는 짝짓기 때 없음(패킷 안 보냄) → 첫 baseTick onChangedBlock(영혼 가속 지우기)이 movement_speed 를 만들어 첫 틱에 그것만
/// - 한 틱 넘게 산 몹을 나중에 보면 둘 다 있음
/// 이름은 1.12 (와이어가 attr16 으로 바꿈). t = 1.12 몹 번호 (m16 은 net_id)
pub fn attrs_created(t: i32, hp: f64, speed: f64) -> Vec<(&'static str, f64)> {
    use crate::mob::m16::N16;
    const HP: &str = "generic.maxHealth";
    const SP: &str = "generic.movementSpeed";
    if let Some(n) = crate::mob::m16::from_net(t) {
        return match n {
            N16::Drowned | N16::Piglin => vec![(SP, speed)],
            _ => vec![],
        };
    }
    match t {
        // 좀비 54 · 허스크 23 · 좀비 주민 27 · 좀비 피글린 57
        54 | 23 | 27 | 57 => vec![(SP, speed)],
        // 슬라임 55 · 마그마 62: setSize — 크기 = √최대 체력
        55 => vec![(HP, hp), (SP, speed)],
        62 => vec![(HP, hp), ("generic.armor", hp.sqrt().round() * 3.0), (SP, speed)],
        100 => vec![("generic.armor", 0.0)],
        95 => vec![(HP, hp)],
        _ => vec![],
    }
}

/// 속성 이름 1.12 → 1.16 (AttributesRename agh, namespaced). 클라 proto::attr12 의 반대
pub fn attr16(k: &str) -> String {
    const R: [(&str, &str); 11] = [
        ("generic.maxHealth", "generic.max_health"),
        ("zombie.spawnReinforcements", "zombie.spawn_reinforcements"),
        ("horse.jumpStrength", "horse.jump_strength"),
        ("generic.followRange", "generic.follow_range"),
        ("generic.knockbackResistance", "generic.knockback_resistance"),
        ("generic.movementSpeed", "generic.movement_speed"),
        ("generic.flyingSpeed", "generic.flying_speed"),
        ("generic.attackDamage", "generic.attack_damage"),
        ("generic.attackKnockback", "generic.attack_knockback"),
        ("generic.attackSpeed", "generic.attack_speed"),
        ("generic.armorToughness", "generic.armor_toughness"),
    ];
    let n = R.iter().find(|r| r.0 == k).map(|r| r.1).unwrap_or(k);
    format!("minecraft:{n}")
}

/// 그림 이름 (1.12 EntityPainting.EnumArt 이름) → 1.16 motive 번호 (registries motive 순서 = 클라 MOTIVES)
pub fn motive16(title: &str) -> i32 {
    const M: [&str; 26] = [
        "Kebab", "Aztec", "Alban", "Aztec2", "Bomb", "Plant", "Wasteland", "Pool", "Courbet", "Sea", "Sunset", "Creebet", "Wanderer", "Graham",
        "Match", "Bust", "Stage", "Void", "SkullAndRoses", "Wither", "Fighters", "Pointer", "Pigscene", "BurningSkull", "Skeleton", "DonkeyKong",
    ];
    M.iter().position(|m| *m == title).unwrap_or(0) as i32
}

/// 1.12 창 종류 문자열 + 칸 수 → 1.16 메뉴 번호 (registries menu 순서, 클라 menu189 의 반대). 말 창은 따로 (HorseScreenOpen)
pub fn menu16(kind: &str, slots: u8) -> Option<i32> {
    Some(match kind {
        "minecraft:chest" | "minecraft:container" => match slots {
            9 => 0,
            18 => 1,
            27 => 2,
            36 => 3,
            45 => 4,
            54 => 5,
            _ => 2,
        },
        "minecraft:dispenser" | "minecraft:dropper" => 6,
        "minecraft:anvil" => 7,
        "minecraft:beacon" => 8,
        "minecraft:brewing_stand" => 10,
        "minecraft:crafting_table" => 11,
        "minecraft:enchanting_table" => 12,
        "minecraft:furnace" => 13,
        "minecraft:hopper" => 15,
        "minecraft:villager" => 18,
        "minecraft:shulker_box" => 19,
        // ---- isflat ---- 1.16.5 모드 작업 블록 (registries menu: blast_furnace 9 · smithing 20 · smoker 21 · stonecutter 23)
        "minecraft:blast_furnace" => 9,
        "minecraft:smithing" => 20,
        "minecraft:smoker" => 21,
        "minecraft:stonecutter" => 23,
        // ---- blk1165 ---- grindstone 14 · lectern 16 · loom 17 · cartography_table 22
        "minecraft:grindstone" => 14,
        "minecraft:lectern" => 16,
        "minecraft:loom" => 17,
        "minecraft:cartography_table" => 22,
        _ => return None,
    })
}

/// 1.16 접속 코덱의 차원 종류 원소 (Login·Respawn 의 차원 NBT). 이름 = minecraft:overworld 등
pub fn dim_element(name: &str) -> Vec<u8> {
    static T: OnceLock<HashMap<String, Vec<u8>>> = OnceLock::new();
    let t = T.get_or_init(|| {
        let mut m = HashMap::new();
        if let Ok((Some(c), _)) = crate::nbt::read_net(CODEC) {
            if let Some(d) = c.compound("minecraft:dimension_type") {
                for e in d.list("value") {
                    if let (Some(n), Some(el)) = (e.compound().map(|c| c.str("name").to_string()), e.compound().and_then(|c| c.compound("element"))) {
                        m.insert(n, net_nbt(el));
                    }
                }
            }
        }
        m
    });
    t.get(name).cloned().unwrap_or_else(|| net_nbt(&crate::nbt::Compound::new()))
}

/// 이름 없는 뿌리 compound (1.16 네트워크 NBT: 형 10 + 이름 길이 0)
pub fn net_nbt(c: &crate::nbt::Compound) -> Vec<u8> {
    crate::nbt::write(c)
}

/// 1.8 차원 번호 → (1.16 세계 이름, 하늘빛)
pub fn world_of(dim: i32) -> (&'static str, bool) {
    match dim {
        -1 => ("minecraft:the_nether", false),
        1 => ("minecraft:the_end", false),
        _ => ("minecraft:overworld", true),
    }
}
