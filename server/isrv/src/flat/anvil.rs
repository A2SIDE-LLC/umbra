//! ---- isflat ---- 1.16 Anvil 청크 형식 읽기·쓰기 (1.16.5 모드 세계).
//! 정품 1.16.5 (공식 이름, 난독은 server_mappings): ChunkSerializer.read/write (`cgy`?) —
//! - 뿌리 {DataVersion 2586, Level{xPos, zPos, LastUpdate, InhabitedTime, Status "full", isLightOn, Biomes int[1024], Heightmaps{}, Sections[…],
//!   Entities, TileEntities, TileTicks, LiquidTicks, PostProcessing, Structures, UpgradeData?}}
//! - 섹션 {Y byte, Palette [{Name, Properties{}}], BlockStates long[], BlockLight byte[2048], SkyLight byte[2048]}.
//!   BlockStates = BitStorage(aer, 1.16 은 long 경계를 넘지 않음), 비트 = max(4, ceil(log2(팔레트 수))) (PalettedContainer.write 의 HashMapPalette 갈래)
//! - Heightmaps 를 비워 두면 정품이 읽을 때 Heightmap.primeHeightmaps 로 다시 만든다 (ChunkSerializer.read: 없는 종류만)
//! - UpgradeData{Indices{"섹션": int[]}, Sides} — 정품이 청크를 「full」로 올릴 때 그 칸마다 Block.updateFromNeighbourShapes 로 모양 속성
//!   (울타리 연결·계단 모양·잎 거리 예약 …)을 다시 계산한다. 1.8 번호로 담긴(보존 칸 없는) 그런 칸을 적어 정품이 맞추게 한다
//! 서버 속 번호는 `flat::up`(새 블록 = 확장 번호, 나머지 = 1.8/1.12 번호) + 잃는 속성은 보존 칸 (`Section::keep`).

use super::{props_of, state16, state_of, up};
use crate::chunk::{Chunk, Section};
use crate::nbt::{Compound, Tag};
use std::sync::{Arc, OnceLock};

/// 1.16.5 SharedConstants.getCurrentVersion().getWorldVersion()
pub const DATA_VERSION: i32 = 2586;

/// 1.16 BitStorage (경계 안 넘음) 에서 칸 하나
fn get_bits(v: &[i64], bits: u32, i: usize) -> u32 {
    let per = (64 / bits) as usize;
    let Some(&l) = v.get(i / per) else { return 0 };
    ((l as u64 >> ((i % per) as u32 * bits)) & ((1u64 << bits) - 1)) as u32
}

/// 이 1.8/1.12 번호가 1.16 상태 여럿을 한 번호로 담는가 (모양·물 잠김 등 — 정품 updateFromNeighbourShapes 로 맞출 칸)
fn ambiguous(raw: u16) -> bool {
    static T: OnceLock<Vec<bool>> = OnceLock::new();
    let t = T.get_or_init(|| {
        let mut v = vec![false; 4096];
        let n = super::table().all.last().map(|b| b.1 + b.2.iter().map(|p| p.1.len() as u32).product::<u32>()).unwrap_or(0);
        for s in 0..n {
            let r = up(s);
            if (r as usize) < 4096 && state16(r) != s {
                v[r as usize] = true;
            }
        }
        v
    });
    t.get(raw as usize).copied().unwrap_or(false)
}

/// 1.8 문(64·71·193..197): 아래 칸 meta(방향·열림) + 위 칸 meta(경첩·전원)를 합친 1.16 상태 (1.8 getActualState 와 같은 합침)
fn door16(c: &Chunk, x: i32, y: i32, z: i32, raw: u16) -> Option<u32> {
    let id = raw >> 4;
    if !matches!(id, 64 | 71 | 193..=197) {
        return None;
    }
    let m = raw & 15;
    let (lo, hi) = if m & 8 != 0 { (c.get(x, y - 1, z), raw) } else { (raw, c.get(x, y + 1, z)) };
    if lo >> 4 != id || hi >> 4 != id {
        return None;
    }
    let s = state16(raw);
    let (name, _) = props_of(s)?;
    let facing = ["east", "south", "west", "north"][(lo & 3) as usize];
    let props = [
        ("facing".to_string(), facing.to_string()),
        ("half".to_string(), if m & 8 != 0 { "upper" } else { "lower" }.to_string()),
        ("hinge".to_string(), if hi & 1 != 0 { "right" } else { "left" }.to_string()),
        ("open".to_string(), if lo & 4 != 0 { "true" } else { "false" }.to_string()),
        ("powered".to_string(), if hi & 2 != 0 { "true" } else { "false" }.to_string()),
    ];
    state_of(name, &props)
}

/// TileTicks 의 블록 이름: 1.8 이름 ↔ 1.16 이름
fn tick_name(n: &str, to16: bool) -> Option<String> {
    if to16 {
        let id = crate::block::block_by_name(n)?;
        crate::datapack::tags::block_name16(id << 4).map(|s| s.to_string())
    } else {
        let s = state_of(&if n.contains(':') { n.to_string() } else { format!("minecraft:{n}") }, &[])?;
        let raw = up(s);
        Some(format!("minecraft:{}", crate::block::row(raw >> 4).name))
    }
}

fn conv_ticks(level: &mut Compound, to16: bool) {
    for key in ["TileTicks", "LiquidTicks"] {
        if let Some(Tag::List(_, l)) = level.get_mut(key) {
            for t in l.iter_mut() {
                if let Tag::Compound(c) = t {
                    if let Some(n) = c.get("i").and_then(|v| v.str()).and_then(|s| tick_name(s, to16)) {
                        c.set("i", Tag::Str(n));
                    }
                }
            }
        }
    }
}

/// 블록 엔티티 id: 1.8 (isrv 속) ↔ 1.16 (정품 BlockEntityType 등록 이름). 1.13 에 없어진 FlowerPot·Music 은 1.16 에 쓰지 않는다
/// (정품 1.13 DataFixer 가 블록 상태로 옮김 — 화분 내용·소리 블록 음은 이미 상태에 있음).
const TE_IDS: [(&str, &str); 25] = [
    ("Furnace", "minecraft:furnace"),
    ("Chest", "minecraft:chest"),
    ("EnderChest", "minecraft:ender_chest"),
    ("RecordPlayer", "minecraft:jukebox"),
    ("Trap", "minecraft:dispenser"),
    ("Dropper", "minecraft:dropper"),
    ("Sign", "minecraft:sign"),
    ("MobSpawner", "minecraft:mob_spawner"),
    ("Piston", "minecraft:piston"),
    ("Cauldron", "minecraft:brewing_stand"),
    ("EnchantTable", "minecraft:enchanting_table"),
    ("Airportal", "minecraft:end_portal"),
    ("Control", "minecraft:command_block"),
    ("Beacon", "minecraft:beacon"),
    ("Skull", "minecraft:skull"),
    ("DLDetector", "minecraft:daylight_detector"),
    ("Hopper", "minecraft:hopper"),
    ("Comparator", "minecraft:comparator"),
    ("Banner", "minecraft:banner"),
    ("EndGateway", "minecraft:end_gateway"),
    ("Structure", "minecraft:structure_block"),
    ("Bed", "minecraft:bed"),
    // ---- blk1165 ---- 통·독서대·모닥불 (모닥불·영혼 모닥불은 같은 BlockEntityType campfire)
    ("Barrel", "minecraft:barrel"),
    ("Lectern", "minecraft:lectern"),
    ("Campfire", "minecraft:campfire"),
];

/// 1.16 아이템 묶음 NBT {id:"minecraft:이름", Count, tag{Damage}} → 서버 꼴 {id: short, Count, Damage}
fn item_down(c: &mut Compound) {
    let Some(name) = c.get("id").and_then(|t| t.str()).map(|s| s.to_string()) else { return };
    let full = crate::datapack::tags::res(&name).unwrap_or(name);
    let Some((id, mut dmg)) = crate::datapack::tags::item_from16(&full) else { return };
    if crate::block::item(id as i32).is_some_and(|r| r.max_damage > 0) {
        dmg = c.compound("tag").map(|t| t.int("Damage") as i16).unwrap_or(0);
        if let Some(Tag::Compound(t)) = c.get_mut("tag") {
            t.remove("Damage");
        }
    }
    c.set("id", Tag::Short(id));
    c.set("Damage", Tag::Short(dmg));
}

/// 서버 꼴 아이템 묶음 → 1.16 (작업 스레드 — 버전은 write 가 1.16.5 로 넣어 둠)
fn item_up16(c: &mut Compound) {
    let dmg = c.int("Damage") as i16;
    let id = match c.get("id") {
        Some(Tag::Str(s)) => match crate::block::item_by_name(s) {
            Some(r) => r.id as i16,
            None => return,
        },
        Some(t) => match t.int() {
            Some(n) => n as i16,
            None => return,
        },
        None => return,
    };
    let Some(name) = crate::v1165::tables::item16(id, dmg).and_then(crate::v1165::tables::item_name16) else { return };
    c.set("id", Tag::Str(if name.contains(':') { name.to_string() } else { format!("minecraft:{name}") }));
    c.remove("Damage");
    if dmg > 0 && crate::block::item(id as i32).is_some_and(|r| r.max_damage > 0) {
        if !matches!(c.get("tag"), Some(Tag::Compound(_))) {
            c.set("tag", Tag::Compound(Compound::new()));
        }
        if let Some(Tag::Compound(t)) = c.get_mut("tag") {
            t.set("Damage", Tag::Int(dmg as i32));
        }
    }
}

fn conv_items(te: &mut Compound, f: fn(&mut Compound)) {
    if let Some(Tag::List(_, l)) = te.get_mut("Items") {
        for t in l.iter_mut() {
            if let Tag::Compound(c) = t {
                f(c);
            }
        }
    }
    if let Some(Tag::Compound(c)) = te.get_mut("RecordItem") {
        f(c);
    }
    // ---- blk1165 ---- 독서대 cdb Book
    if let Some(Tag::Compound(c)) = te.get_mut("Book") {
        f(c);
    }
}

/// TileEntities: 1.16 → 서버 (read). 아는 id 만 1.8 id·아이템 꼴로, 모르는 것(통·종·캠프파이어 …)은 그대로 둔다 (다시 쓸 때 그대로 나감)
fn tiles_down(level: &mut Compound) {
    let Some(Tag::List(_, l)) = level.get_mut("TileEntities") else { return };
    for t in l.iter_mut() {
        let Tag::Compound(c) = t else { continue };
        let id = c.str("id").to_string();
        let to = TE_IDS.iter().find(|(_, b)| *b == id).map(|(a, _)| *a).or(match id.as_str() {
            // 확장 블록 용광로·훈연기 = 화로 틀 (container/tiles.rs of_block)
            "minecraft:blast_furnace" | "minecraft:smoker" => Some("Furnace"),
            _ => None,
        });
        if let Some(a) = to {
            c.set("id", Tag::Str(a.into()));
            conv_items(c, item_down);
        }
    }
}

/// TileEntities: 서버 → 1.16 (write). 1.8 id 인 것만. 화로 틀은 그 칸 블록(용광로·훈연기)으로 id 를 고른다
fn tiles_up(c: &Chunk, level: &mut Compound) {
    let Some(Tag::List(_, l)) = level.get_mut("TileEntities") else { return };
    l.retain(|t| !matches!(t.compound().map(|c| c.str("id")), Some("FlowerPot" | "Music")));
    for t in l.iter_mut() {
        let Tag::Compound(te) = t else { continue };
        let id = te.str("id").to_string();
        let Some(&(_, mut to)) = TE_IDS.iter().find(|(a, _)| *a == id) else { continue };
        if id == "Furnace" {
            let (x, y, z) = (te.int("x") as i32, te.int("y") as i32, te.int("z") as i32);
            if let Some((b, _)) = super::ext(c.get(x & 15, y, z & 15)) {
                if b.name == "minecraft:blast_furnace" || b.name == "minecraft:smoker" {
                    to = if b.name == "minecraft:smoker" { "minecraft:smoker" } else { "minecraft:blast_furnace" };
                }
            }
        }
        te.set("id", Tag::Str(to.into()));
        conv_items(te, item_up16);
    }
}

/// 1.13+ 청크 NBT → 서버 청크. 1.16.5 모드가 아니면 확장 블록은 공기로(그 버전 서버엔 없는 블록), 보존 칸 없음
pub fn read(root: &Compound, sky: bool) -> Option<Chunk> {
    let level = root.compound("Level")?;
    let x = level.opt_int("xPos")? as i32;
    let z = level.opt_int("zPos")? as i32;
    let on = super::on();
    let mut c = Chunk::empty(x, z, sky);
    for t in level.list("Sections") {
        let Some(s) = t.compound() else { continue };
        let y = s.int("Y") as i32;
        if !(0..16).contains(&y) {
            continue;
        }
        let pal: Vec<u32> = s
            .list("Palette")
            .iter()
            .map(|p| {
                let Some(p) = p.compound() else { return 0 };
                let props: Vec<(String, String)> = p.compound("Properties").map(|pr| pr.0.iter().map(|(k, v)| (k.clone(), v.str().unwrap_or("").to_string())).collect()).unwrap_or_default();
                state_of(p.str("Name"), &props).unwrap_or(0)
            })
            .collect();
        let mut sec = Section::new(sky);
        let mut blocks = [0u16; 4096];
        let mut keep: Vec<(u16, u16)> = Vec::new();
        if let (false, Some(bs)) = (pal.is_empty(), s.longs("BlockStates")) {
            let bits = (u32::BITS - (pal.len() as u32 - 1).leading_zeros()).max(4);
            // 팔레트 번호 → 서버 raw (같은 상태가 많으니 팔레트 단위로 한 번)
            let conv: Vec<(u16, bool)> = pal
                .iter()
                .map(|&s16| {
                    let mut r = up(s16);
                    if !on && r >= super::EXT_RAW_FIRST {
                        r = 0;
                    }
                    (r, on && state16(r) != s16)
                })
                .collect();
            for (i, b) in blocks.iter_mut().enumerate() {
                let k = get_bits(bs, bits, i) as usize;
                let Some(&(r, lossy)) = conv.get(k) else { continue };
                *b = r;
                if lossy {
                    keep.push((i as u16, pal[k] as u16));
                }
            }
        } else if let Some(&s16) = pal.first() {
            // 팔레트 하나뿐이고 BlockStates 없음 (정품은 안 만들지만 안전하게)
            blocks = [up(s16); 4096];
        }
        sec.blocks = Arc::new(blocks);
        if !keep.is_empty() {
            sec.keep = Some(Arc::new(keep));
        }
        if let Some(bl) = s.bytes("BlockLight").filter(|a| a.len() == 2048) {
            Arc::make_mut(&mut sec.block_light).copy_from_slice(bl);
        }
        if sky {
            if let Some(sl) = s.bytes("SkyLight").filter(|a| a.len() == 2048) {
                Arc::make_mut(&mut sec.sky_light).copy_from_slice(sl);
            }
        }
        sec.recount();
        if sec.count == 0 && s.bytes("BlockLight").is_none() && s.bytes("SkyLight").is_none() {
            continue;
        }
        c.sections[y as usize] = Some(sec);
    }
    if let Some(b) = level.ints("Biomes").filter(|b| b.len() == 1024) {
        // 2D 바이옴 (1.8 규칙용) = 바다 높이 근처 층(y4 = 16 → y 64)의 4×4 칸
        for zz in 0..16usize {
            for xx in 0..16usize {
                let i = (16 << 4) | ((zz >> 2) << 2) | (xx >> 2);
                c.biomes[zz << 4 | xx] = b[i].clamp(0, 255) as u8;
            }
        }
        c.biomes16 = Some(Arc::new(b.to_vec()));
    }
    c.recalc_height();
    let status = level.str("Status");
    c.populated = status.is_empty() || status == "full" || status == "minecraft:full";
    c.light_populated = level.boolean("isLightOn");
    let managed = ["xPos", "zPos", "Sections", "Biomes", "Heightmaps", "LastUpdate", "Status", "isLightOn", "UpgradeData"];
    for (k, v) in &level.0 {
        if !managed.contains(&k.as_str()) {
            c.extra.0.push((k.clone(), v.clone()));
        }
    }
    conv_ticks(&mut c.extra, false);
    tiles_down(&mut c.extra);
    c.flat = on;
    c.dirty = false;
    Some(c)
}

/// 서버 청크 → 1.16 청크 NBT (작업 스레드에서도 부른다 — 버전 thread_local 을 보지 않는 표만 쓴다)
pub fn write(c: &Chunk, world_time: i64) -> Compound {
    // 작업 스레드는 버전이 1.8.9 라 확장·1.12 이름표가 안 보인다 — 이 함수 동안만 1.16.5 (thread_local, 다른 스레드 영향 없음)
    let prev = crate::ver::current();
    crate::ver::set_current(crate::ver::SrvVer::V1_16_5);
    let r = write_inner(c, world_time);
    crate::ver::set_current(prev);
    r
}

fn write_inner(c: &Chunk, world_time: i64) -> Compound {
    let mut level = Compound::new();
    level.set("xPos", Tag::Int(c.x));
    level.set("zPos", Tag::Int(c.z));
    level.set("LastUpdate", Tag::Long(world_time));
    level.set("Status", Tag::Str(if c.populated { "full" } else { "features" }.into()));
    level.set("isLightOn", Tag::Byte(c.light_populated as i8));
    let biomes = match &c.biomes16 {
        Some(b) => b.to_vec(),
        None => (0..1024)
            .map(|i| {
                let (x4, z4) = (i & 3, (i >> 2) & 3);
                let b = c.biomes[(z4 * 4) * 16 + x4 * 4];
                if b == 255 { 1 } else { b as i32 }
            })
            .collect(),
    };
    level.set("Biomes", Tag::Ints(biomes));
    level.set("Heightmaps", Tag::Compound(Compound::new()));
    let mut secs = Vec::new();
    let mut upgrade = Compound::new();
    for (sy, s) in c.sections.iter().enumerate() {
        let Some(s) = s else { continue };
        let keep = s.keep.as_deref().map(|v| v.as_slice()).unwrap_or(&[]);
        let mut states = [0u32; 4096];
        let mut fix: Vec<i32> = Vec::new();
        let mut kj = 0;
        for (i, st) in states.iter_mut().enumerate() {
            let raw = s.blocks[i];
            while kj < keep.len() && (keep[kj].0 as usize) < i {
                kj += 1;
            }
            if kj < keep.len() && keep[kj].0 as usize == i {
                *st = keep[kj].1 as u32;
                continue;
            }
            *st = state16(raw);
            if raw >> 4 != 0 && (raw as usize) < 4096 {
                let (x, y, z) = (c.x * 16 + (i & 15) as i32, sy as i32 * 16 + (i >> 8) as i32, c.z * 16 + ((i >> 4) & 15) as i32);
                if let Some(d) = door16(c, x & 15, y, z & 15, raw) {
                    *st = d;
                } else if ambiguous(raw) {
                    fix.push(i as i32);
                }
            }
        }
        if s.count == 0 && s.block_light.iter().all(|&b| b == 0) {
            continue;
        }
        let mut pal: Vec<u32> = Vec::new();
        let mut ix = std::collections::HashMap::new();
        // 정품 PalettedContainer: 처음에 공기(기본값)가 팔레트 0 — 공기가 없어도 남는다 (정품 저장본과 같게)
        ix.insert(0u32, 0u32);
        pal.push(0);
        let idx: Vec<u32> = states
            .iter()
            .map(|&s| {
                *ix.entry(s).or_insert_with(|| {
                    pal.push(s);
                    (pal.len() - 1) as u32
                })
            })
            .collect();
        let bits = (u32::BITS - (pal.len() as u32 - 1).leading_zeros()).max(4);
        let per = (64 / bits) as usize;
        let mut longs = vec![0i64; 4096usize.div_ceil(per)];
        for (i, &v) in idx.iter().enumerate() {
            longs[i / per] |= ((v as u64) << ((i % per) as u32 * bits)) as i64;
        }
        let palette: Vec<Tag> = pal
            .iter()
            .map(|&s| {
                let mut e = Compound::new();
                match props_of(s) {
                    Some((name, props)) => {
                        e.set("Name", Tag::Str(name.to_string()));
                        if !props.is_empty() {
                            let mut p = Compound::new();
                            for (k, v) in props {
                                p.set(k, Tag::Str(v.to_string()));
                            }
                            e.set("Properties", Tag::Compound(p));
                        }
                    }
                    None => e.set("Name", Tag::Str("minecraft:air".into())),
                }
                Tag::Compound(e)
            })
            .collect();
        let mut t = Compound::new();
        t.set("Y", Tag::Byte(sy as i8));
        t.set("Palette", Tag::List(10, palette));
        t.set("BlockStates", Tag::Longs(longs));
        t.set("BlockLight", Tag::Bytes(s.block_light.to_vec()));
        if c.sky {
            t.set("SkyLight", Tag::Bytes(s.sky_light.to_vec()));
        }
        secs.push(Tag::Compound(t));
        if !fix.is_empty() {
            upgrade.set(&sy.to_string(), Tag::Ints(fix));
        }
    }
    level.set("Sections", Tag::List(10, secs));
    if !upgrade.0.is_empty() {
        let mut u = Compound::new();
        u.set("Indices", Tag::Compound(upgrade));
        u.set("Sides", Tag::Byte(0));
        level.set("UpgradeData", Tag::Compound(u));
    }
    for (k, v) in &c.extra.0 {
        level.set(k, v.clone());
    }
    conv_ticks(&mut level, true);
    tiles_up(c, &mut level);
    for (k, def) in [("Entities", 10u8), ("TileEntities", 10), ("TileTicks", 10), ("LiquidTicks", 10), ("PostProcessing", 9)] {
        if !level.has(k) {
            level.set(k, Tag::List(def, if k == "PostProcessing" { (0..16).map(|_| Tag::List(2, vec![])).collect() } else { vec![] }));
        }
    }
    if !level.has("InhabitedTime") {
        level.set("InhabitedTime", Tag::Long(0));
    }
    if !level.has("Structures") {
        let mut s = Compound::new();
        s.set("References", Tag::Compound(Compound::new()));
        s.set("Starts", Tag::Compound(Compound::new()));
        level.set("Structures", Tag::Compound(s));
    }
    let mut root = Compound::new();
    root.set("Level", Tag::Compound(level));
    root.set("DataVersion", Tag::Int(DATA_VERSION));
    root
}
