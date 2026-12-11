//! ---- fix12s-struct ---- 1.12 구조물(엔드 도시·엔드 배·이글루·화석·삼림 대저택)을 서버 본체에 붙이는 곳.
//!
//! - 틀·노획표는 정품 에셋이라 저장소에 없다. 서버가 켜질 때 정품 1.12.2 jar 를 찾아 `assets/minecraft/structures/*.nbt`
//!   (bcg TemplateManager 가 jar 에서 읽는 것과 같은 길)과 `loot_tables/*.json` 을 읽는다. jar 가 없으면 한 줄 기록하고
//!   그 구조물만 짓지 않는다 (서버는 그대로 돈다).
//! - 찾는 순서: 환경값 `MC189RS_JAR_1122` → server.properties `eklise-vanilla-jar-1122` → `vanilla-1.12.2/server.jar`·`client.jar`
//!   (작업 폴더·실행 파일 옆·~/mc189rs) → 정품 런처 `.minecraft/versions/1.12.2/1.12.2.jar` (클라 src/ver/v1122/assets.rs 와 같은 꼴).
//!   1.16.5 서버도 서버 속 블록은 1.12 번호라 같은 1.12.2 jar 틀을 쓴다 (1.16 jar 의 data/minecraft/structures 는 1.13 평평 이름 — 안 씀).
//! - 틀이 놓은 블록 엔티티(1.12 `minecraft:chest` 꼴)는 isrv 저장 이름(`Chest`)으로 바꿔 청크에 넣고, 세울 엔티티는 틱마다
//!   `/summon` 길(cmd_item)로 세운다 (셜커·변명자·소환사 AI 는 fix12s-mob 몫 — 등록만 되면 그 몹으로).

use crate::nbt::{Compound, Tag};
use isrv_worldgen::structure::template::Nbt;
use std::path::PathBuf;
use std::sync::OnceLock;

/// server.properties 의 jar 경로 (서버가 켜질 때 한 번 — props 를 읽은 뒤 init 앞)
static PROP_JAR: OnceLock<Option<String>> = OnceLock::new();

pub fn set_prop_jar(p: Option<&str>) {
    let _ = PROP_JAR.set(p.map(str::to_string));
}

fn home() -> PathBuf {
    std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from).unwrap_or_default()
}

fn minecraft_dir() -> PathBuf {
    if let Some(a) = std::env::var_os("APPDATA") {
        return PathBuf::from(a).join(".minecraft");
    }
    if cfg!(target_os = "macos") {
        return home().join("Library/Application Support/minecraft");
    }
    home().join(".minecraft")
}

/// 정품 1.12.2 jar 자리 (없으면 None)
pub fn jar_path() -> Option<PathBuf> {
    static P: OnceLock<Option<PathBuf>> = OnceLock::new();
    P.get_or_init(|| {
        if let Some(p) = std::env::var_os("MC189RS_JAR_1122") {
            return Some(PathBuf::from(p)).filter(|p| p.exists());
        }
        if let Some(Some(p)) = PROP_JAR.get() {
            let p = PathBuf::from(p);
            if p.exists() {
                return Some(p);
            }
        }
        let mut c: Vec<PathBuf> = Vec::new();
        let exe = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.to_path_buf()));
        for f in ["server.jar", "client.jar"] {
            let rel = std::path::Path::new("vanilla-1.12.2").join(f);
            c.push(rel.clone());
            c.extend(exe.as_ref().map(|d| d.join(&rel)));
            c.push(home().join("mc189rs").join(&rel));
        }
        c.extend(crate::jar1165::launcher_jar_of("1.12.2")); // ---- v1165fix ---- 月蝕 런처가 받은 jar (정품 런처 jar 보다 먼저)
        c.push(minecraft_dir().join("versions").join("1.12.2").join("1.12.2.jar"));
        c.into_iter().find(|p| p.exists())
    })
    .clone()
}

fn jar() -> Option<&'static crate::datapack::zip::Zip> {
    static Z: OnceLock<Option<crate::datapack::zip::Zip>> = OnceLock::new();
    Z.get_or_init(|| {
        let p = jar_path();
        let z = p.as_deref().and_then(crate::datapack::zip::Zip::open);
        match (&p, &z) {
            (Some(p), Some(_)) => eprintln!("[isrv] 1.12 구조물 틀·노획표: 정품 jar {}", p.display()),
            _ => eprintln!(
                "[isrv] 정품 1.12.2 jar 를 못 찾음 — 엔드 도시·이글루·화석·삼림 대저택은 짓지 않음 (月蝕 런처의 파일 받기가 vanilla-1.12.2/client.jar 를 받는다 · MC189RS_JAR_1122 또는 server.properties eklise-vanilla-jar-1122)"
            ),
        }
        z
    })
    .as_ref()
}

/// jar 안 파일 하나
pub fn jar_read(path: &str) -> Option<Vec<u8>> {
    jar()?.read(path)
}

/// 생성기에 틀 읽기를 건넨다 (여러 번 불러도 한 번). 1.12 이상 서버만
pub fn init() {
    if !crate::ver::current().v19() {
        return;
    }
    static ONCE: OnceLock<()> = OnceLock::new();
    ONCE.get_or_init(|| {
        isrv_worldgen::structure::template::set_loader(Box::new(|name: &str| {
            let raw = jar_read(&format!("assets/minecraft/structures/{name}.nbt"))?;
            let mut out = Vec::new();
            use std::io::Read;
            flate2::read::GzDecoder::new(&raw[..]).read_to_end(&mut out).ok()?;
            Some(out)
        }));
    });
}

/// 틀 NBT → isrv NBT
pub fn to_tag(n: &Nbt) -> Tag {
    match n {
        Nbt::Byte(v) => Tag::Byte(*v),
        Nbt::Short(v) => Tag::Short(*v),
        Nbt::Int(v) => Tag::Int(*v),
        Nbt::Long(v) => Tag::Long(*v),
        Nbt::Float(v) => Tag::Float(*v),
        Nbt::Double(v) => Tag::Double(*v),
        Nbt::ByteArray(v) => Tag::Bytes(v.iter().map(|&b| b as u8).collect()),
        Nbt::Str(s) => Tag::Str(s.clone()),
        Nbt::List(t, v) => Tag::List(*t, v.iter().map(to_tag).collect()),
        Nbt::Compound(v) => {
            let mut c = Compound::new();
            for (k, x) in v {
                c.set(k, to_tag(x));
            }
            Tag::Compound(c)
        }
        Nbt::IntArray(v) => Tag::Ints(v.clone()),
        // 1.12 에 긴 정수 배열 타일은 없다
        Nbt::LongArray(v) => Tag::List(4, v.iter().map(|&x| Tag::Long(x)).collect()),
    }
}

/// 1.11+ 블록 엔티티 등록 이름 (avj 등록 표) → isrv 저장 이름 (1.8 꼴 + 1.9~1.12 새것)
pub fn te_id(id: &str) -> &str {
    match id.strip_prefix("minecraft:").unwrap_or(id) {
        "chest" => "Chest",
        "ender_chest" => "EnderChest",
        "furnace" => "Furnace",
        "jukebox" => "RecordPlayer",
        "dispenser" => "Trap",
        "dropper" => "Dropper",
        "sign" => "Sign",
        "mob_spawner" => "MobSpawner",
        "noteblock" => "Music",
        "piston" => "Piston",
        "brewing_stand" => "Cauldron",
        "enchanting_table" => "EnchantTable",
        "end_portal" => "Airportal",
        "beacon" => "Beacon",
        "skull" => "Skull",
        "daylight_detector" => "DLDetector",
        "hopper" => "Hopper",
        "comparator" => "Comparator",
        "flower_pot" => "FlowerPot",
        "banner" => "Banner",
        "structure_block" => "Structure",
        "end_gateway" => "EndGateway",
        "command_block" => "Control",
        "shulker_box" => crate::v1122::blocks::SHULKER_TE,
        "bed" => "Bed",
        _ => id,
    }
}

/// 생성기 Tile::Nbt → 청크 TileEntities 줄
pub fn tile_compound(n: &Nbt) -> Compound {
    let mut c = match to_tag(n) {
        Tag::Compound(c) => c,
        _ => Compound::new(),
    };
    let id = te_id(c.str("id")).to_string();
    c.set("id", Tag::Str(id));
    c
}

/// 틀 NBT → SNBT (/summon 데이터 칸)
fn snbt(n: &Nbt) -> String {
    match to_tag(n) {
        Tag::Compound(c) => crate::snbt::write(&c),
        _ => "{}".into(),
    }
}

/// 생성기가 남긴 엔티티를 세운다 (틱마다 — dim.rs). 1.12 이상 서버만
pub fn tick(srv: &mut crate::server::Server) {
    if !srv.props.ver.v19() {
        return;
    }
    // 엔드 도시 것은 end.rs take_spawns (Spawn::Entity) 가 세운다
    let list = srv.world.gen.take_entity_spawns();
    for e in list {
        spawn(srv, &e);
    }
}

/// 하나 세우기: `/summon <1.12 이름> x y z {NBT + Rotation}` 를 콘솔로
pub fn spawn(srv: &mut crate::server::Server, e: &isrv_worldgen::structure::endcity::EntSpawn) {
    let mut n = e.nbt.clone();
    n.remove("Pos");
    n.remove("UUIDMost");
    n.remove("UUIDLeast");
    n.remove("UUID");
    n.set("Rotation", Nbt::List(5, vec![Nbt::Float(e.yaw), Nbt::Float(e.pitch)]));
    let line = format!("summon {} {} {} {} {}", e.id, e.x, e.y, e.z, snbt(&n));
    let out = crate::cmd::run(srv, None, &line);
    if out.iter().any(|s| s.contains("summon.failed") || s.contains("outOfWorld")) {
        eprintln!("[isrv] 구조물 엔티티 {} 를 못 세움 ({:.1},{:.1},{:.1}): {:?}", e.id, e.x, e.y, e.z, out);
    }
}

#[cfg(test)]
mod tests {
    use isrv_worldgen::structure::{endcity, mansion, template::{Rot, TPiece}};
    use isrv_worldgen::rand::JavaRandom as R;

    fn fnv(h: u64, s: &str) -> u64 {
        s.bytes().fold(h, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3))
    }

    fn line(p: &TPiece) -> String {
        let b = p.bb;
        format!("{} {} {} {} {} {} {} {} {} {} {} {}", p.name, p.pos.0, p.pos.1, p.pos.2, p.place.rot as usize, p.place.mirror as usize, b.x0, b.y0, b.z0, b.x1, b.y1, b.z1)
    }

    /// 정품 1.12.2 bbi.a(엔드 도시)·bcd.a(대저택) 조각 목록 + 상자(틀 크기)가 같은가 — 정품 jar 가 있을 때만
    /// (`MC189RS_JAR_1122=…/client.jar`, 없으면 건너뜀을 찍고 끝). 대조값 data/physref1122/struct1122.txt (tools/dump/StructDump1122.java)
    #[test]
    fn pieces_with_boxes_match_vanilla_jar() {
        if super::jar_path().is_none() {
            eprintln!("[건너뜀] 정품 1.12.2 jar 없음 — MC189RS_JAR_1122 로 지정");
            return;
        }
        crate::ver::set_current(crate::ver::SrvVer::V1_12_2);
        super::init();
        assert!(endcity::templates_present(), "jar 에서 endcity 틀");
        let want = include_str!("../../../../data/physref1122/struct1122.txt");
        let (mut nm, mut nc) = (0, 0);
        for l in want.lines() {
            let f: Vec<&str> = l.split_whitespace().collect();
            match f.first().copied() {
                Some("mansion") => {
                    let (s, r): (i64, usize) = (f[1].parse().unwrap(), f[2].parse().unwrap());
                    let pos = (8 + 16 * s as i32, 64 + s as i32, -8 - 16 * s as i32);
                    let specs = mansion::layout(pos, Rot::ALL[r], &mut R::new(s * 1000003 + r as i64));
                    let list: Vec<TPiece> = specs.iter().map(|p| mansion::piece(p).expect("대저택 틀")).collect();
                    let h = list.iter().fold(0xcbf29ce484222325u64, |h, p| fnv(h, &format!("{}\n", line(p))));
                    assert_eq!((list.len(), format!("{h:x}")), (f[3].parse().unwrap(), f[5].to_string()), "대저택 씨앗 {s} 돌림 {r}");
                    nm += 1;
                }
                Some("city") => {
                    let (s, r): (i64, usize) = (f[1].parse().unwrap(), f[2].parse().unwrap());
                    let mut list = Vec::new();
                    endcity::start_house_tower((8 + 16 * s as i32, 70, 8 - 32 * s as i32), Rot::ALL[r], &mut list, &mut R::new(s * 7919 + 13));
                    let h = list.iter().fold(0xcbf29ce484222325u64, |h, p| fnv(h, &format!("{}\n", line(p))));
                    if format!("{h:x}") != f[5] && s == 1 {
                        let mine: Vec<String> = list.iter().map(line).collect();
                        for w in want.lines().skip_while(|x| !x.starts_with("city 1 ")).skip(1).take_while(|x| x.starts_with("p ")) {
                            assert!(mine.iter().any(|m| m == &w[2..]), "도시 조각 {w}");
                        }
                    }
                    assert_eq!((list.len(), format!("{h:x}")), (f[3].parse().unwrap(), f[5].to_string()), "도시 씨앗 {s} 돌림 {r}");
                    nc += 1;
                }
                _ => {}
            }
        }
        assert_eq!((nm, nc), (16, 24));
    }
}
