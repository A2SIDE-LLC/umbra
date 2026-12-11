//! level.dat (정품 ato WorldInfo + atp SaveHandler) 와 playerdata/<uuid>.dat.
//! 읽은 Data 컴파운드를 통째로 들고 있다가 우리가 다루는 칸만 바꿔 다시 쓴다 (모르는 칸 보존).

use crate::nbt::{self, Compound, Tag};
use std::io;
use std::path::{Path, PathBuf};

pub struct Level {
    pub dir: PathBuf,
    pub data: Compound,
}

impl Level {
    /// atp.d() loadWorldInfo: level.dat, 안 되면 level.dat_old
    pub fn load(dir: &Path) -> Option<Level> {
        for f in ["level.dat", "level.dat_old"] {
            let Ok(bytes) = std::fs::read(dir.join(f)) else { continue };
            if let Ok(root) = nbt::read_gzip(&bytes) {
                if let Some(d) = root.compound("Data") {
                    return Some(Level { dir: dir.to_path_buf(), data: d.clone() });
                }
            }
        }
        None
    }

    /// ato(adp, String) 새 월드 (adp WorldSettings: seed, gameType, mapFeatures, hardcore, worldType)
    pub fn create(dir: &Path, name: &str, seed: i64, game_type: i32, hardcore: bool, cheats: bool, generator: &str, generator_options: &str, map_features: bool) -> Level {
        let mut d = Compound::new();
        d.set("RandomSeed", Tag::Long(seed));
        d.set("generatorName", Tag::Str(generator.to_string()));
        d.set("generatorVersion", Tag::Int(if generator == "default" { 1 } else { 0 }));
        d.set("generatorOptions", Tag::Str(generator_options.to_string()));
        d.set("GameType", Tag::Int(game_type));
        d.set("MapFeatures", Tag::Byte(map_features as i8));
        d.set("SpawnX", Tag::Int(0));
        d.set("SpawnY", Tag::Int(64));
        d.set("SpawnZ", Tag::Int(0));
        d.set("Time", Tag::Long(0));
        d.set("DayTime", Tag::Long(0));
        d.set("SizeOnDisk", Tag::Long(0));
        d.set("LastPlayed", Tag::Long(now_ms()));
        d.set("LevelName", Tag::Str(name.to_string()));
        d.set("version", Tag::Int(19133));
        d.set("clearWeatherTime", Tag::Int(0));
        d.set("rainTime", Tag::Int(0));
        d.set("raining", Tag::Byte(0));
        d.set("thunderTime", Tag::Int(0));
        d.set("thundering", Tag::Byte(0));
        d.set("hardcore", Tag::Byte(hardcore as i8));
        d.set("initialized", Tag::Byte(0));
        d.set("allowCommands", Tag::Byte(cheats as i8));
        d.set("Difficulty", Tag::Byte(2));
        d.set("DifficultyLocked", Tag::Byte(0));
        let mut rules = Compound::new();
        for (k, v) in DEFAULT_RULES {
            // ---- 버전 사슬 ---- 1.7.10 agy 에 없는 규칙은 새 세계에 안 쓴다
            if !crate::ver::current().has_rule(k) {
                continue;
            }
            rules.set(k, Tag::Str(v.to_string()));
        }
        d.set("GameRules", Tag::Compound(rules));
        Level { dir: dir.to_path_buf(), data: d }
    }

    pub fn seed(&self) -> i64 {
        self.data.int("RandomSeed")
    }
    pub fn spawn(&self) -> (i32, i32, i32) {
        (self.data.int("SpawnX") as i32, self.data.int("SpawnY") as i32, self.data.int("SpawnZ") as i32)
    }
    pub fn set_spawn(&mut self, x: i32, y: i32, z: i32) {
        self.data.set("SpawnX", Tag::Int(x));
        self.data.set("SpawnY", Tag::Int(y));
        self.data.set("SpawnZ", Tag::Int(z));
    }
    pub fn time(&self) -> i64 {
        self.data.int("Time")
    }
    pub fn day_time(&self) -> i64 {
        self.data.int("DayTime")
    }
    pub fn set_time(&mut self, total: i64, day: i64) {
        self.data.set("Time", Tag::Long(total));
        self.data.set("DayTime", Tag::Long(day));
    }
    pub fn game_type(&self) -> i32 {
        self.data.int("GameType") as i32
    }
    pub fn hardcore(&self) -> bool {
        self.data.boolean("hardcore")
    }
    pub fn difficulty(&self) -> u8 {
        self.data.opt_int("Difficulty").unwrap_or(2) as u8
    }
    pub fn generator(&self) -> String {
        let g = self.data.str("generatorName");
        if g.is_empty() { "default".into() } else { g.to_string() }
    }
    pub fn rule(&self, k: &str) -> String {
        // ---- 버전 사슬 ---- 1.7.10 에 없는 규칙(randomTickSpeed 등)은 세계에 값이 있어도 정품 1.7 고정 동작 = 1.8 기본값
        if !crate::ver::current().has_rule(k) {
            return DEFAULT_RULES.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string()).unwrap_or_default();
        }
        if let Some(r) = self.data.compound("GameRules") {
            if let Some(v) = r.get(k).and_then(Tag::str) {
                return v.to_string();
            }
        }
        DEFAULT_RULES.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string()).unwrap_or_default()
    }
    pub fn rule_bool(&self, k: &str) -> bool {
        self.rule(k) == "true"
    }
    pub fn set_rule(&mut self, k: &str, v: &str) {
        if self.data.compound("GameRules").is_none() {
            self.data.set("GameRules", Tag::Compound(Compound::new()));
        }
        self.data.compound_mut("GameRules").unwrap().set(k, Tag::Str(v.to_string()));
    }

    /// atp.a(ato, dn) saveWorldInfoWithPlayer
    pub fn save(&mut self, host_player: Option<Compound>) -> io::Result<()> {
        self.data.set("LastPlayed", Tag::Long(now_ms()));
        if let Some(p) = host_player {
            self.data.set("Player", Tag::Compound(p));
        }
        let mut root = Compound::new();
        root.set("Data", Tag::Compound(self.data.clone()));
        std::fs::create_dir_all(&self.dir)?;
        nbt::save_gzip_file(&self.dir.join("level.dat"), &root)
    }

    pub fn host_player(&self) -> Option<&Compound> {
        self.data.compound("Player")
    }

    pub fn player_path(&self, uuid: u128) -> PathBuf {
        self.dir.join("playerdata").join(format!("{}.dat", uuid_string(uuid)))
    }

    pub fn load_player(&self, uuid: u128) -> Option<Compound> {
        // ---- isrvscale ---- 자동 저장이 넘긴 쓰기가 남아 있으면 끝난 뒤에 읽는다
        crate::fileio::wait();
        std::fs::read(self.player_path(uuid)).ok().and_then(|b| nbt::read_gzip(&b).ok())
    }

    /// atp.a(wn) writePlayerData: playerdata/<uuid>.dat (임시 파일 후 바꿔치기)
    pub fn save_player(&self, uuid: u128, c: &Compound) -> io::Result<()> {
        // ---- isrvscale ---- 앞서 넘긴 비동기 쓰기 뒤에 (같은 파일이 옛 내용으로 덮이지 않게)
        crate::fileio::wait();
        let path = self.player_path(uuid);
        std::fs::create_dir_all(path.parent().unwrap())?;
        let tmp = path.with_extension("dat.tmp");
        std::fs::write(&tmp, nbt::write_gzip(c)?)?;
        std::fs::rename(tmp, path)
    }
}

impl Level {
    /// ---- isrvscale ---- 자동 저장용: 같은 내용을 쓰기 스레드가 gzip·기록 (fileio.rs)
    pub fn save_player_async(&self, uuid: u128, c: Compound) {
        crate::fileio::write(self.player_path(uuid), true, move || nbt::write_gzip(&c));
    }
}

/// adk GameRules 의 1.8.9 기본값
pub const DEFAULT_RULES: &[(&str, &str)] = &[
    ("doFireTick", "true"),
    ("mobGriefing", "true"),
    ("keepInventory", "false"),
    ("doMobSpawning", "true"),
    ("doMobLoot", "true"),
    ("doTileDrops", "true"),
    ("doEntityDrops", "true"),
    ("commandBlockOutput", "true"),
    ("naturalRegeneration", "true"),
    ("doDaylightCycle", "true"),
    ("logAdminCommands", "true"),
    ("showDeathMessages", "true"),
    ("randomTickSpeed", "3"),
    ("sendCommandFeedback", "true"),
    ("reducedDebugInfo", "false"),
    // ---- isrv12c ---- 1.12.2 amr 생성자 순서 (ver::RULES_112_ONLY — 1.7.10·1.8.9 에는 없음)
    ("spectatorsGenerateChunks", "true"),
    ("spawnRadius", "10"),
    ("disableElytraMovementCheck", "false"),
    ("maxEntityCramming", "24"),
    ("doWeatherCycle", "true"),
    ("doLimitedCrafting", "false"),
    ("maxCommandChainLength", "65536"),
    ("announceAdvancements", "true"),
    ("gameLoopFunction", "-"),
];

/// `yyyy-MM-dd_HH.mm.ss` (정품 x.a 의 SimpleDateFormat("yyyy-MM-dd_HH.mm.ss") — 서버 기본 시간대).
/// 리눅스에서는 libc localtime_r 로 로컬 시간대를 쓴다. 다른 곳은 UTC (미확인).
pub fn stamp(ms: i64) -> String {
    let (y, mo, d, h, mi, s) = local_parts(ms);
    format!("{y:04}-{mo:02}-{d:02}_{h:02}.{mi:02}.{s:02}")
}

/// (년, 월, 일, 시, 분, 초) — 로컬 시간대
#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn local_parts(ms: i64) -> (i32, u32, u32, u32, u32, u32) {
    // glibc struct tm (x86_64): int 9개 + long + char*
    #[repr(C)]
    struct Tm {
        tm_sec: i32,
        tm_min: i32,
        tm_hour: i32,
        tm_mday: i32,
        tm_mon: i32,
        tm_year: i32,
        tm_wday: i32,
        tm_yday: i32,
        tm_isdst: i32,
        tm_gmtoff: i64,
        tm_zone: *const u8,
    }
    extern "C" {
        fn localtime_r(t: *const i64, out: *mut Tm) -> *mut Tm;
    }
    let secs: i64 = ms.div_euclid(1000);
    // SAFETY: localtime_r 는 초를 struct tm 으로 채운다. 포인터가 null 이면 실패로 본다
    unsafe {
        let mut tm = Tm { tm_sec: 0, tm_min: 0, tm_hour: 0, tm_mday: 1, tm_mon: 0, tm_year: 70, tm_wday: 0, tm_yday: 0, tm_isdst: 0, tm_gmtoff: 0, tm_zone: std::ptr::null() };
        if !localtime_r(&secs, &mut tm).is_null() {
            return ((tm.tm_year + 1900) as i32, (tm.tm_mon + 1) as u32, tm.tm_mday as u32, tm.tm_hour as u32, tm.tm_min as u32, tm.tm_sec as u32);
        }
    }
    utc_parts(ms)
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
fn local_parts(ms: i64) -> (i32, u32, u32, u32, u32, u32) {
    utc_parts(ms)
}

/// UTC (년, 월, 일, 시, 분, 초) — civil_from_days (Howard Hinnant)
pub fn utc_parts(ms: i64) -> (i32, u32, u32, u32, u32, u32) {
    let secs = ms.div_euclid(1000);
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y as i32, m as u32, d as u32, (rem / 3600) as u32, ((rem % 3600) / 60) as u32, (rem % 60) as u32)
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

pub fn uuid_string(u: u128) -> String {
    let h = format!("{u:032x}");
    format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
}

/// RFC 1321 MD5 (UUID.nameUUIDFromBytes 용)
pub fn md5(data: &[u8]) -> [u8; 16] {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    let k: Vec<u32> = (0..64).map(|i| ((i as f64 + 1.0).sin().abs() * 4294967296.0) as u32).collect();
    let mut h = [0x67452301u32, 0xefcdab89, 0x98badcfe, 0x10325476];
    let mut msg = data.to_vec();
    let bitlen = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bitlen.to_le_bytes());
    for chunk in msg.chunks(64) {
        let m: Vec<u32> = chunk.chunks(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
        let [mut a, mut b, mut c, mut d] = h;
        for i in 0..64 {
            let (f, g) = match i / 16 {
                0 => ((b & c) | (!b & d), i),
                1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                2 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let t = d;
            d = c;
            c = b;
            b = b.wrapping_add(a.wrapping_add(f).wrapping_add(k[i]).wrapping_add(m[g]).rotate_left(S[i]));
            a = t;
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
    }
    let mut out = [0u8; 16];
    for i in 0..4 {
        out[i * 4..i * 4 + 4].copy_from_slice(&h[i].to_le_bytes());
    }
    out
}

/// UUID.nameUUIDFromBytes(("OfflinePlayer:" + name).getBytes(UTF_8))
pub fn offline_uuid(name: &str) -> u128 {
    let mut b = md5(format!("OfflinePlayer:{name}").as_bytes());
    b[6] = (b[6] & 0x0f) | 0x30;
    b[8] = (b[8] & 0x3f) | 0x80;
    u128::from_be_bytes(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn offline_uuid_matches_java() {
        assert_eq!(uuid_string(offline_uuid("Notch")), "b50ad385-829d-3141-a216-7e7d7539ba7f");
    }
    #[test]
    fn level_save_load() {
        let dir = crate::scratch().join(format!("isrv-level-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut l = Level::create(&dir, "w", -5, 1, false, true, "flat", "", true);
        l.set_spawn(1, 2, 3);
        l.save(None).unwrap();
        l.save(None).unwrap();
        assert!(dir.join("level.dat_old").exists());
        let l2 = Level::load(&dir).unwrap();
        assert_eq!((l2.seed(), l2.spawn(), l2.game_type()), (-5, (1, 2, 3), 1));
        assert_eq!(l2.rule("doDaylightCycle"), "true");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
