//! ---- fix12s-struct ---- 1.12 구조물 블록 (255, 정품 aul BlockStructure · awe TileEntityStructure · pa "MC|Struct" · bcg TemplateManager).
//!
//! - 타일 NBT `id="Structure"`: name·author·metadata·posX/Y/Z(−32..32)·sizeX/Y/Z(0..32)·rotation·mirror·mode(SAVE/LOAD/CORNER/DATA)·
//!   ignoreEntities·powered·showair·showboundingbox·integrity·seed (awe.b(fy) 그대로). 블록 메타 = 모드 번호 (save 0 load 1 corner 2 data 3).
//! - 창은 정품 클라가 스스로 연다 (awe.a(aed) 는 클라 쪽에서만 창). 서버는 타일을 S35(ih 동작 7)로 보내고 "MC|Struct" 를 받는다.
//! - 저장: 세계 폴더 `structures/<이름>.nbt` (gzip, bcj.a(fy) 꼴 — palette·blocks·entities·size·author·DataVersion 1343).
//!   불러오기: 세계 폴더 → 정품 jar `assets/minecraft/structures/` (bcg.a 순서). 틀 놓기는 isrv-worldgen template.rs.
//! - 미확인: 레드스톤으로 저장/불러오기(aul.a neighborChanged·powered), 엔티티 저장(bcj.a(amu,et,et) 엔티티 목록 — 저장 안 함),
//!   크기 찾기(awe.p)는 ±80 안 "불린 청크의 타일"만 본다 (정품은 상자 안 블록을 다 읽어 청크도 불러옴).

use crate::nbt::{Compound, Tag};
use crate::server::Server;
use isrv_worldgen::structure::template::{self, Mirror, Nbt, Place, Rot, Template};

pub const BLOCK: u16 = 255;
const MODES: [&str; 4] = ["SAVE", "LOAD", "CORNER", "DATA"];
const ROTS: [&str; 4] = ["NONE", "CLOCKWISE_90", "CLOCKWISE_180", "COUNTERCLOCKWISE_90"];
const MIRRORS: [&str; 3] = ["NONE", "LEFT_RIGHT", "FRONT_BACK"];

fn mode_index(s: &str) -> Option<usize> {
    MODES.iter().position(|m| *m == s)
}

/// 새 타일 (awe 기본값: posY 1, 크기 0, 모드 DATA, ignoreEntities·showboundingbox 참, integrity 1)
pub fn default_tile(x: i32, y: i32, z: i32, author: &str) -> Compound {
    let mut c = Compound::new();
    c.set("id", Tag::Str("Structure".into()));
    c.set("x", Tag::Int(x));
    c.set("y", Tag::Int(y));
    c.set("z", Tag::Int(z));
    c.set("name", Tag::Str(String::new()));
    c.set("author", Tag::Str(author.into()));
    c.set("metadata", Tag::Str(String::new()));
    for (k, v) in [("posX", 0), ("posY", 1), ("posZ", 0), ("sizeX", 0), ("sizeY", 0), ("sizeZ", 0)] {
        c.set(k, Tag::Int(v));
    }
    c.set("rotation", Tag::Str("NONE".into()));
    c.set("mirror", Tag::Str("NONE".into()));
    c.set("mode", Tag::Str("DATA".into()));
    c.set("ignoreEntities", Tag::Byte(1));
    c.set("powered", Tag::Byte(0));
    c.set("showair", Tag::Byte(0));
    c.set("showboundingbox", Tag::Byte(1));
    c.set("integrity", Tag::Float(1.0));
    c.set("seed", Tag::Long(0));
    c
}

fn tile(srv: &Server, x: i32, y: i32, z: i32) -> Option<Compound> {
    crate::tile::get_nbt(srv, x, y, z).filter(|t| t.str("id") == "Structure")
}

fn save_tile(srv: &mut Server, x: i32, y: i32, z: i32, c: Compound) {
    // awe.J / a(a): 블록 메타 = 모드
    if let Some(m) = mode_index(c.str("mode")) {
        let s = srv.world.get(x, y, z);
        if s >> 4 == BLOCK && (s & 15) as usize != m {
            crate::tick::set_block(srv, x, y, z, BLOCK << 4 | m as u16);
        }
    }
    crate::tile::put_nbt(srv, x, y, z, c);
    crate::tile::send_update(srv, x, y, z);
}

/// aul.a(…, vp, aip) onBlockPlacedBy: 타일을 만들고 놓은 사람 이름을 author 로 (awe.a(vp))
pub fn placed(srv: &mut Server, i: usize, x: i32, y: i32, z: i32) {
    let name = srv.players[i].name.clone();
    // aul.a(…, int, vp) getStateForPlacement: 늘 DATA (아이템 메타와 무관)
    save_tile(srv, x, y, z, default_tile(x, y, z, &name));
}

/// aul.a onBlockActivated → awe.a(aed): canUseCommandBlock (크리에이티브 + op 2) 일 때만 (창은 클라가 연다 — 타일만 보내 줌)
pub fn activate(srv: &mut Server, i: usize, x: i32, y: i32, z: i32) -> bool {
    if !(srv.players[i].creative() && crate::cmd_perm::op_level(srv, i) >= 2) {
        return false;
    }
    if tile(srv, x, y, z).is_none() {
        let mut c = default_tile(x, y, z, "");
        let m = (srv.world.get(x, y, z) & 15) as usize;
        c.set("mode", Tag::Str(MODES.get(m).unwrap_or(&"DATA").to_string()));
        crate::tile::put_nbt(srv, x, y, z, c);
    }
    crate::tile::send_update(srv, x, y, z);
    true
}

fn chat_key(srv: &Server, i: usize, key: &str, args: &[&str]) {
    let mut o = crate::proto::Out::id(0x02);
    o.string(&crate::proto::translate_json(key, args)).i8(0);
    srv.players[i].conn.send(o);
}

fn varlong(b: &mut crate::proto::Buf) -> std::io::Result<i64> {
    let mut v: u64 = 0;
    for k in 0..10 {
        let c = b.u8()?;
        v |= ((c & 0x7F) as u64) << (7 * k);
        if c & 0x80 == 0 {
            return Ok(v as i64);
        }
    }
    Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "VarLong too big"))
}

/// g.b ILLEGAL_STRUCTURE_CHARACTERS → '_'
fn clean_name(s: &str) -> String {
    s.chars().map(|c| if "/\n\r\t\0\u{c}`?*\\<>|\":".contains(c) { '_' } else { c }).collect()
}

/// pa "MC|Struct": 자리 · 동작(1 갱신 2 저장 3 불러오기 4 크기 찾기) · 모드 · 이름 · 자리 차이 · 크기 · 뒤집기 · 돌림 · 메타 ·
/// 엔티티 무시 · 공기 보기 · 상자 보기 · 온전함 · 씨앗(VarLong)
pub fn on_plugin(srv: &mut Server, i: usize, data: &[u8]) {
    if !(srv.players[i].creative() && crate::cmd_perm::op_level(srv, i) >= 2) {
        return;
    }
    if let Err(e) = handle(srv, i, data) {
        eprintln!("[isrv] Couldn't set structure block: {e}");
    }
}

fn handle(srv: &mut Server, i: usize, data: &[u8]) -> std::io::Result<()> {
    let mut b = crate::proto::Buf::new(data);
    let (x, y, z) = (b.i32()?, b.i32()?, b.i32()?);
    let Some(mut c) = tile(srv, x, y, z) else { return Ok(()) };
    let action = b.i8()?;
    let bad = |m: &str| std::io::Error::new(std::io::ErrorKind::InvalidData, m.to_string());
    // awe.a.valueOf — 모르는 이름이면 IllegalArgumentException (정품은 통째로 실패)
    let mode = b.string(32)?;
    mode_index(&mode).ok_or_else(|| bad("mode"))?;
    let name = clean_name(&b.string(64)?);
    let (px, py, pz) = (b.i32()?.clamp(-32, 32), b.i32()?.clamp(-32, 32), b.i32()?.clamp(-32, 32));
    let (sx, sy, sz) = (b.i32()?.clamp(0, 32), b.i32()?.clamp(0, 32), b.i32()?.clamp(0, 32));
    let mirror = b.string(32)?;
    MIRRORS.iter().position(|m| *m == mirror).ok_or_else(|| bad("mirror"))?;
    let rot = b.string(32)?;
    ROTS.iter().position(|m| *m == rot).ok_or_else(|| bad("rotation"))?;
    let meta = b.string(128)?;
    let (ign, air, bbox) = (b.bool()?, b.bool()?, b.bool()?);
    let integ = b.f32()?.clamp(0.0, 1.0);
    let seed = varlong(&mut b)?;
    c.set("mode", Tag::Str(mode));
    c.set("name", Tag::Str(name.clone()));
    for (k, v) in [("posX", px), ("posY", py), ("posZ", pz), ("sizeX", sx), ("sizeY", sy), ("sizeZ", sz)] {
        c.set(k, Tag::Int(v));
    }
    c.set("mirror", Tag::Str(mirror));
    c.set("rotation", Tag::Str(rot));
    c.set("metadata", Tag::Str(meta));
    c.set("ignoreEntities", Tag::Byte(ign as i8));
    c.set("showair", Tag::Byte(air as i8));
    c.set("showboundingbox", Tag::Byte(bbox as i8));
    c.set("integrity", Tag::Float(integ));
    c.set("seed", Tag::Long(seed));
    save_tile(srv, x, y, z, c.clone());
    match action {
        2 => {
            let ok = save_structure(srv, &c);
            chat_key(srv, i, if ok { "structure_block.save_success" } else { "structure_block.save_failure" }, &[&name]);
        }
        3 => {
            if !(c.str("mode") == "LOAD" && load_template(srv, &name).is_some()) {
                chat_key(srv, i, "structure_block.load_not_found", &[&name]);
            } else if load_structure(srv, x, y, z, true) {
                chat_key(srv, i, "structure_block.load_success", &[&name]);
            } else {
                chat_key(srv, i, "structure_block.load_prepare", &[&name]);
            }
        }
        4 => {
            if detect_size(srv, x, y, z) {
                chat_key(srv, i, "structure_block.size_success", &[&name]);
            } else {
                chat_key(srv, i, "structure_block.size_failure", &[]);
            }
        }
        _ => {}
    }
    crate::tile::send_update(srv, x, y, z);
    Ok(())
}

/// nf 경로 (이름공간은 버린다 — bcg 는 getResourcePath 만 씀)
fn file_of(srv: &Server, name: &str) -> std::path::PathBuf {
    let path = name.split_once(':').map(|(_, p)| p).unwrap_or(name);
    srv.level.dir.join("structures").join(format!("{path}.nbt"))
}

/// bcg.b(MinecraftServer, nf): 세계 폴더 → jar. 없으면 None
pub fn load_template(srv: &Server, name: &str) -> Option<Template> {
    if name.is_empty() {
        return None;
    }
    let raw = std::fs::read(file_of(srv, name)).ok().or_else(|| {
        let path = name.split_once(':').map(|(_, p)| p).unwrap_or(name);
        super::structgen::jar_read(&format!("assets/minecraft/structures/{path}.nbt"))
    })?;
    let mut out = Vec::new();
    use std::io::Read;
    flate2::read::GzDecoder::new(&raw[..]).read_to_end(&mut out).ok()?;
    Template::from_nbt(&Nbt::parse(&out)?)
}

fn to_nbt(t: &Tag) -> Nbt {
    match t {
        Tag::Byte(v) => Nbt::Byte(*v),
        Tag::Short(v) => Nbt::Short(*v),
        Tag::Int(v) => Nbt::Int(*v),
        Tag::Long(v) => Nbt::Long(*v),
        Tag::Float(v) => Nbt::Float(*v),
        Tag::Double(v) => Nbt::Double(*v),
        Tag::Bytes(v) => Nbt::ByteArray(v.iter().map(|&b| b as i8).collect()),
        Tag::Str(s) => Nbt::Str(s.clone()),
        Tag::List(k, v) => Nbt::List(*k, v.iter().map(to_nbt).collect()),
        Tag::Compound(c) => Nbt::Compound(c.0.iter().map(|(k, v)| (k.clone(), to_nbt(v))).collect()),
        Tag::Ints(v) => Nbt::IntArray(v.clone()),
        Tag::Longs(v) => Nbt::LongArray(v.clone()), // isflat 이 더한 롱 배열
        Tag::End => Nbt::Compound(vec![]),
    }
}

/// isrv 타일 이름 → 1.11+ 등록 이름 (structgen::te_id 의 거꾸로)
fn te_name12(id: &str) -> String {
    const T: [(&str, &str); 24] = [
        ("Chest", "chest"), ("EnderChest", "ender_chest"), ("Furnace", "furnace"), ("RecordPlayer", "jukebox"), ("Trap", "dispenser"),
        ("Dropper", "dropper"), ("Sign", "sign"), ("MobSpawner", "mob_spawner"), ("Music", "noteblock"), ("Piston", "piston"),
        ("Cauldron", "brewing_stand"), ("EnchantTable", "enchanting_table"), ("Airportal", "end_portal"), ("Beacon", "beacon"), ("Skull", "skull"),
        ("DLDetector", "daylight_detector"), ("Hopper", "hopper"), ("Comparator", "comparator"), ("FlowerPot", "flower_pot"), ("Banner", "banner"),
        ("Structure", "structure_block"), ("EndGateway", "end_gateway"), ("Control", "command_block"), ("Bed", "bed"),
    ];
    if id == super::blocks::SHULKER_TE {
        return "minecraft:shulker_box".into();
    }
    T.iter().find(|(a, _)| *a == id).map(|(_, b)| format!("minecraft:{b}")).unwrap_or_else(|| id.to_string())
}

/// bcj.a(amu, et, et, boolean, aow) takeBlocksFromWorld (구조물 공허 217 은 뺌) + bcj.a(fy) writeToNBT
fn capture(srv: &mut Server, from: (i32, i32, i32), size: (i32, i32, i32), author: &str) -> Nbt {
    let mut palette: Vec<u16> = Vec::new();
    let (mut full, mut te, mut other) = (Vec::new(), Vec::new(), Vec::new());
    if size.0 >= 1 && size.1 >= 1 && size.2 >= 1 {
        // et.b(작은 쪽, 큰 쪽): x 가 가장 빨리, 그다음 y, z
        for z in 0..size.2 {
            for y in 0..size.1 {
                for x in 0..size.0 {
                    let (wx, wy, wz) = (from.0 + x, from.1 + y, from.2 + z);
                    srv.world.load_chunk(wx >> 4, wz >> 4);
                    let s = if (0..256).contains(&wy) { srv.world.get(wx, wy, wz) } else { 0 };
                    if s >> 4 == template::STRUCTURE_VOID {
                        continue;
                    }
                    let tag = crate::tile::get_nbt(srv, wx, wy, wz).map(|mut c| {
                        c.0.retain(|(k, _)| k != "x" && k != "y" && k != "z");
                        let id = te_name12(c.str("id"));
                        c.set("id", Tag::Str(id));
                        to_nbt(&Tag::Compound(c))
                    });
                    let full_cube = crate::block::row(s >> 4).opaque_cube;
                    let e = ((x, y, z), s, tag);
                    if e.2.is_some() {
                        te.push(e);
                    } else if !full_cube {
                        other.push(e);
                    } else {
                        full.push(e);
                    }
                }
            }
        }
    }
    let ints = |v: [i32; 3]| Nbt::List(3, v.iter().map(|&x| Nbt::Int(x)).collect());
    let mut blocks = Vec::new();
    for ((x, y, z), s, tag) in full.into_iter().chain(te).chain(other) {
        let k = match palette.iter().position(|&p| p == s) {
            Some(k) => k,
            None => {
                palette.push(s);
                palette.len() - 1
            }
        };
        let mut b = vec![("pos".to_string(), ints([x, y, z])), ("state".to_string(), Nbt::Int(k as i32))];
        if let Some(t) = tag {
            b.push(("nbt".to_string(), t));
        }
        blocks.push(Nbt::Compound(b));
    }
    let pal: Vec<Nbt> = palette
        .iter()
        .map(|&s| {
            let (name, props) = template::state_name(s);
            let mut c = vec![("Name".to_string(), Nbt::Str(name))];
            if !props.is_empty() {
                c.push(("Properties".to_string(), Nbt::Compound(props.into_iter().map(|(k, v)| (k, Nbt::Str(v))).collect())));
            }
            Nbt::Compound(c)
        })
        .collect();
    Nbt::Compound(vec![
        ("palette".into(), Nbt::List(10, pal)),
        ("blocks".into(), Nbt::List(10, blocks)),
        ("entities".into(), Nbt::List(10, vec![])),
        ("size".into(), ints([size.0.max(0), size.1.max(0), size.2.max(0)])),
        ("author".into(), Nbt::Str(author.into())),
        ("DataVersion".into(), Nbt::Int(1343)),
    ])
}

/// awe.b(true) saveStructure: SAVE 모드·이름 있음 → 틀 담아 세계 폴더에 쓴다
pub fn save_structure(srv: &mut Server, c: &Compound) -> bool {
    let name = c.str("name").to_string();
    if c.str("mode") != "SAVE" || name.trim().is_empty() {
        return false;
    }
    let (x, y, z) = (c.int("x") as i32, c.int("y") as i32, c.int("z") as i32);
    let from = (x + c.int("posX") as i32, y + c.int("posY") as i32, z + c.int("posZ") as i32);
    let size = (c.int("sizeX") as i32, c.int("sizeY") as i32, c.int("sizeZ") as i32);
    let n = capture(srv, from, size, c.str("author"));
    let Tag::Compound(root) = super::structgen::to_tag(&n) else { return false };
    let path = file_of(srv, &name);
    if let Some(d) = path.parent() {
        if std::fs::create_dir_all(d).is_err() {
            return false;
        }
    }
    crate::nbt::write_gzip(&root).and_then(|b| std::fs::write(&path, b)).is_ok()
}

/// 서버 세계에 틀 놓기 다리
struct W<'a> {
    srv: &'a mut Server,
}

impl isrv_worldgen::WorldAccess for W<'_> {
    fn get_block(&mut self, x: i32, y: i32, z: i32) -> u16 {
        if !(0..256).contains(&y) {
            return 0;
        }
        self.srv.world.load_chunk(x >> 4, z >> 4);
        self.srv.world.get(x, y, z)
    }
    fn set_block(&mut self, x: i32, y: i32, z: i32, state: u16) {
        if !(0..256).contains(&y) {
            return;
        }
        self.srv.world.load_chunk(x >> 4, z >> 4);
        crate::tile::remove(self.srv, x, y, z);
        crate::tick::set_block(self.srv, x, y, z, state);
    }
    fn height(&mut self, x: i32, z: i32) -> i32 {
        self.srv.world.top_y(x, z)
    }
    fn biome(&mut self, _x: i32, _z: i32) -> u8 {
        1
    }
    fn set_tile(&mut self, x: i32, y: i32, z: i32, t: isrv_worldgen::structure::Tile) {
        crate::tile::put_nbt(self.srv, x, y, z, crate::gen_vanilla::tile_nbt(x, y, z, &t));
        crate::tile::send_update_later(self.srv, x, y, z);
    }
}

/// awe.c(true) loadStructure: LOAD 모드 → 틀 크기가 타일 크기와 다르면 크기만 맞추고 거짓(load_prepare), 같으면 놓는다
/// (bch: 뒤집기·돌림·엔티티 무시, 구조물 블록도 놓음(b(false)), 온전함 < 1 이면 그 값과 씨앗)
pub fn load_structure(srv: &mut Server, x: i32, y: i32, z: i32, need_size: bool) -> bool {
    let Some(mut c) = tile(srv, x, y, z) else { return false };
    let name = c.str("name").to_string();
    if c.str("mode") != "LOAD" || name.trim().is_empty() {
        return false;
    }
    let Some(t) = load_template(srv, &name) else { return false };
    let same = (c.int("sizeX") as i32, c.int("sizeY") as i32, c.int("sizeZ") as i32) == t.size;
    if !same {
        c.set("sizeX", Tag::Int(t.size.0));
        c.set("sizeY", Tag::Int(t.size.1));
        c.set("sizeZ", Tag::Int(t.size.2));
        save_tile(srv, x, y, z, c.clone());
        if need_size {
            return false;
        }
    }
    let rot = Rot::ALL[ROTS.iter().position(|r| *r == c.str("rotation")).unwrap_or(0)];
    let mirror = [Mirror::None, Mirror::LeftRight, Mirror::FrontBack][MIRRORS.iter().position(|r| *r == c.str("mirror")).unwrap_or(0)];
    let integ = match c.get("integrity") {
        Some(Tag::Float(f)) => *f,
        _ => 1.0,
    };
    let place = Place { rot, mirror, ignore_entities: c.boolean("ignoreEntities"), ignore_structure_block: false, integrity: if integ < 1.0 { integ.clamp(0.0, 1.0) } else { 1.0 }, ..Default::default() };
    let seed = c.int("seed");
    let pos = (x + c.int("posX") as i32, y + c.int("posY") as i32, z + c.int("posZ") as i32);
    let mut rng = (integ < 1.0 && seed != 0).then(|| isrv_worldgen::rand::JavaRandom::new(seed));
    let ents = t.place(&mut W { srv }, pos, &place, rng.as_mut());
    for e in ents {
        let id = e.nbt.get("id").and_then(Nbt::str).unwrap_or("").to_string();
        if id.is_empty() {
            continue;
        }
        let es = isrv_worldgen::structure::endcity::EntSpawn { id, x: e.x, y: e.y, z: e.z, yaw: e.yaw, pitch: e.pitch, nbt: e.nbt };
        super::structgen::spawn(srv, &es);
    }
    true
}

/// awe.p() detectSize: SAVE 모드에서 ±80 (y 0..255) 안 같은 이름 CORNER 블록들로 상자를 잡는다
pub fn detect_size(srv: &mut Server, x: i32, y: i32, z: i32) -> bool {
    let Some(mut c) = tile(srv, x, y, z) else { return false };
    if c.str("mode") != "SAVE" {
        return false;
    }
    let name = c.str("name").to_string();
    let mut found: Vec<(i32, i32, i32)> = Vec::new();
    for (&(cx, cz), ch) in srv.world.chunks.iter() {
        if (cx * 16 + 15) < x - 80 || cx * 16 > x + 80 || (cz * 16 + 15) < z - 80 || cz * 16 > z + 80 {
            continue;
        }
        for t in ch.extra.list("TileEntities").iter().filter_map(|t| t.compound()) {
            let p = (t.int("x") as i32, t.int("y") as i32, t.int("z") as i32);
            if t.str("id") == "Structure" && t.str("mode") == "CORNER" && t.str("name") == name && (p.0 - x).abs() <= 80 && (p.2 - z).abs() <= 80 {
                found.push(p);
            }
        }
    }
    if found.is_empty() {
        return false;
    }
    // getAllInBoxMutable 순서 (z 바깥 · y · x 안)
    found.sort_by_key(|p| (p.2, p.1, p.0));
    let first = if found.len() > 1 { found[0] } else { (x, y, z) };
    let (mut a, mut b, mut cc, mut d, mut e, mut f) = (first.0, first.1, first.2, first.0, first.1, first.2);
    for p in &found {
        if p.0 < a {
            a = p.0;
        } else if p.0 > d {
            d = p.0;
        }
        if p.1 < b {
            b = p.1;
        } else if p.1 > e {
            e = p.1;
        }
        if p.2 < cc {
            cc = p.2;
        } else if p.2 > f {
            f = p.2;
        }
    }
    if d - a > 1 && e - b > 1 && f - cc > 1 {
        for (k, v) in [("posX", a - x + 1), ("posY", b - y + 1), ("posZ", cc - z + 1), ("sizeX", d - a - 1), ("sizeY", e - b - 1), ("sizeZ", f - cc - 1)] {
            c.set(k, Tag::Int(v));
        }
        save_tile(srv, x, y, z, c);
        true
    } else {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(s: &mut Server, x: i32, y: i32, z: i32, st: u16) {
        crate::tick::set_block(s, x, y, z, st);
    }

    /// 저장(SAVE) → 세계 폴더 .nbt → 다른 자리에 불러오기(LOAD): 처음엔 크기만 맞추고(load_prepare), 다음에 놓음. 돌림 90 도
    #[test]
    fn save_then_load_rotated() {
        crate::ver::set_current(crate::ver::SrvVer::V1_12_2);
        let mut s = crate::randtick::tests::overworld("v12-structblock");
        s.props.ver = crate::ver::SrvVer::V1_12_2;
        // 3×2×2: 돌 · 참나무 계단(동쪽 = 메타 0) · 상자
        set(&mut s, 1, 4, 1, 1 << 4);
        set(&mut s, 2, 4, 1, 53 << 4);
        set(&mut s, 3, 4, 1, 54 << 4 | 2);
        set(&mut s, 1, 5, 2, 5 << 4 | 1);
        let mut ch = Compound::new();
        ch.set("id", Tag::Str("Chest".into()));
        for (k, v) in [("x", 3), ("y", 4), ("z", 1)] {
            ch.set(k, Tag::Int(v));
        }
        ch.set("Items", Tag::List(10, vec![]));
        crate::tile::put_nbt(&mut s, 3, 4, 1, ch);
        set(&mut s, 0, 4, 0, BLOCK << 4);
        let mut c = default_tile(0, 4, 0, "t");
        c.set("mode", Tag::Str("SAVE".into()));
        c.set("name", Tag::Str("lane:box".into()));
        for (k, v) in [("posX", 1), ("posY", 0), ("posZ", 1), ("sizeX", 3), ("sizeY", 2), ("sizeZ", 2)] {
            c.set(k, Tag::Int(v));
        }
        crate::tile::put_nbt(&mut s, 0, 4, 0, c.clone());
        assert!(save_structure(&mut s, &c), "저장");
        let t = load_template(&s, "lane:box").expect("다시 읽기");
        assert_eq!(t.size, (3, 2, 2));
        // 공기 포함 12칸
        assert_eq!(t.blocks.len(), 12);
        // 불러오기 블록
        set(&mut s, 10, 4, 10, BLOCK << 4 | 1);
        let mut l = default_tile(10, 4, 10, "t");
        l.set("mode", Tag::Str("LOAD".into()));
        l.set("name", Tag::Str("lane:box".into()));
        l.set("rotation", Tag::Str("CLOCKWISE_90".into()));
        crate::tile::put_nbt(&mut s, 10, 4, 10, l);
        assert!(!load_structure(&mut s, 10, 4, 10, true), "크기가 달라 먼저 맞춤");
        assert_eq!(tile(&s, 10, 4, 10).unwrap().int("sizeX"), 3);
        assert!(load_structure(&mut s, 10, 4, 10, true), "이번엔 놓음");
        // 돌림 90: (x,y,z) → (−z, y, x), 자리 = 블록 + (0,1,0)
        let at = |dx: i32, dy: i32, dz: i32| (10 - dz, 5 + dy, 10 + dx);
        let p = at(0, 0, 0);
        assert_eq!(s.world.get(p.0, p.1, p.2), 1 << 4, "돌");
        let p = at(1, 0, 0);
        // 계단 동(0) → 돌림 90 = 남(2)
        assert_eq!(s.world.get(p.0, p.1, p.2), 53 << 4 | 2, "계단 돌림");
        let p = at(2, 0, 0);
        assert_eq!(s.world.get(p.0, p.1, p.2) >> 4, 54, "상자");
        assert!(crate::tile::get_nbt(&s, p.0, p.1, p.2).is_some_and(|t| t.str("id") == "Chest"), "상자 타일");
        let p = at(0, 1, 1);
        assert_eq!(s.world.get(p.0, p.1, p.2), 5 << 4 | 1, "가문비 판자");
        crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
    }

    #[test]
    fn detect_size_from_corners() {
        crate::ver::set_current(crate::ver::SrvVer::V1_12_2);
        let mut s = crate::randtick::tests::overworld("v12-structcorner");
        s.props.ver = crate::ver::SrvVer::V1_12_2;
        for (p, mode) in [((0, 4, 0), "SAVE"), ((5, 8, 6), "CORNER"), ((-2, 4, 2), "CORNER")] {
            set(&mut s, p.0, p.1, p.2, BLOCK << 4);
            let mut c = default_tile(p.0, p.1, p.2, "");
            c.set("mode", Tag::Str(mode.into()));
            c.set("name", Tag::Str("k".into()));
            crate::tile::put_nbt(&mut s, p.0, p.1, p.2, c);
        }
        assert!(detect_size(&mut s, 0, 4, 0));
        let c = tile(&s, 0, 4, 0).unwrap();
        // 모서리 (−2,4,2)·(5,8,6) 사이 안쪽: x −1..4, y 5..7, z 3..5
        assert_eq!((c.int("posX"), c.int("posY"), c.int("posZ"), c.int("sizeX"), c.int("sizeY"), c.int("sizeZ")), (-1, 1, 3, 6, 3, 3));
        assert_eq!(s.world.get(0, 4, 0), BLOCK << 4, "모드 SAVE = 메타 0");
        crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
    }
}
