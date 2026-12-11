//! server.properties — 전용 서버 ko DedicatedServer · kn DedicatedPlayerList · kl PropertyManager 의 항목과 기본값.
//! 통합 서버(bpo IntegratedServer)는 파일을 안 읽고 고정값 — `Props::integrated()` 가 그 값이다 (bpo.i(): d·e·f·g·h 모두 true,
//! 명령 블록 bpo.al() = true, 보호 MinecraftServer.a(adm, cj, wn) = 늘 false, 높이 256, 세계 크기 29999984).
//! 전용 서버 기본값은 `Props::dedicated()` (ko.i() 의 `this.o.a("키", 기본)`).
//!
//! 정품과 다른 점: kl.b() 저장은 java.util.Properties.store(머리 주석 + 날짜 + 해시 순서)인데 여기선 있던 줄 순서를 지키고
//! 없는 키를 끝에 붙인다. server-ip 는 serve 예제가 일부러 읽지 않는다(실수로 바깥에 열리지 않게 — --bind 로만).

use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct Props {
    /// MinecraftServer.ae() isDedicatedServer (ko true · bpo false)
    pub dedicated: bool,
    /// MinecraftServer.ag() spawn-animals (A)
    pub spawn_animals: bool,
    /// MinecraftServer.ah() spawn-npcs (B)
    pub spawn_npcs: bool,
    /// ko.W() spawn-monsters (통합 서버는 MinecraftServer.W() = true 지만 싱글이라 난이도로 정함)
    pub spawn_monsters: bool,
    /// MinecraftServer.aj() pvp (C)
    pub pvp: bool,
    /// MinecraftServer.ak() allow-flight (D)
    pub allow_flight: bool,
    /// MinecraftServer.C() allow-nether
    pub allow_nether: bool,
    /// MinecraftServer.al() enable-command-block
    pub command_blocks: bool,
    /// MinecraftServer.aw() spawn-protection (ko 기본 16 — super.aw())
    pub spawn_protection: i32,
    /// MinecraftServer.an() max-build-height (ko: (값 + 8) / 16 × 16 을 64..256 으로)
    pub build_limit: i32,
    /// MinecraftServer.aI() max-world-size (1..29999984)
    pub max_world_size: i32,
    /// MinecraftServer.ax() force-gamemode (U)
    pub force_gamemode: bool,
    /// ko.m() gamemode — 새 세계 GameType · force-gamemode 가 덮는 값. None = 세계 것 (통합 서버)
    pub gamemode: Option<u8>,
    /// ko.n() difficulty — 전용 서버는 시작할 때마다 세계에 덮어쓴다 (MinecraftServer.a(oj)). None = 세계 것
    pub difficulty: Option<u8>,
    /// MinecraftServer.aB() announce-player-achievements
    pub announce_achievements: bool,
    /// MinecraftServer.ab()/ac() resource-pack · resource-pack-hash (lx.a(ek, lf) 접속 때 S48)
    pub resource_pack: String,
    pub resource_pack_hash: String,
    /// ko.aS() max-tick-time (ms, 0 이하 = 감시 없음 — kp ServerHangWatchdog)
    pub max_tick_time: i64,
    /// ko.p() op-permission-level
    pub op_level: i32,
    /// kn white-list (None = 통합 서버: 화이트리스트 꺼짐 그대로)
    pub white_list: Option<bool>,
    /// ko.r() broadcast-console-to-ops · ko.q() broadcast-rcon-to-ops
    pub broadcast_console: bool,
    pub broadcast_rcon: bool,
    /// player-idle-timeout (분) — /setidletimeout 이 파일에 다시 쓴다 (ko.d(int))
    pub idle_timeout: i32,
    /// 읽은 파일 (ko.d / kn.a 가 다시 쓸 때)
    pub file: Option<PathBuf>,
    /// 읽은 그대로의 키 → 값 (serve 예제가 포트·motd 등을 꺼낸다)
    pub raw: HashMap<String, String>,
    /// ---- 버전 사슬 ---- 서버 버전 `eklise-version` (월식 키, 없거나 모르는 값 = 1.8.9). 띄울 때 한 번 정한다 (docs/lanes/isrv-versions.md)
    pub ver: crate::ver::SrvVer,
}

impl Default for Props {
    fn default() -> Self {
        Props::integrated()
    }
}

impl Props {
    /// bpo 고정값
    pub fn integrated() -> Props {
        Props {
            dedicated: false,
            spawn_animals: true,
            spawn_npcs: true,
            spawn_monsters: true,
            pvp: true,
            allow_flight: true,
            allow_nether: true,
            command_blocks: true,
            spawn_protection: 0,
            build_limit: 256,
            max_world_size: 29999984,
            force_gamemode: false,
            gamemode: None,
            difficulty: None,
            announce_achievements: true,
            resource_pack: String::new(),
            resource_pack_hash: String::new(),
            max_tick_time: 0,
            op_level: 4,
            white_list: None,
            broadcast_console: true,
            broadcast_rcon: true,
            idle_timeout: 0,
            file: None,
            raw: HashMap::new(),
            ver: crate::ver::SrvVer::V1_8_9,
        }
    }

    /// ko 기본값 (파일에 아무 키도 없을 때)
    pub fn dedicated() -> Props {
        Props::from_map(HashMap::new())
    }

    /// kl.a(키, 기본): 없으면 기본. 숫자가 아니면 기본 (kl.a(String, int) 의 NumberFormatException → 기본으로 다시 씀)
    pub fn from_map(raw: HashMap<String, String>) -> Props {
        let b = |k: &str, d: bool| raw.get(k).map(|v| v == "true").unwrap_or(d);
        let i = |k: &str, d: i64| raw.get(k).and_then(|v| v.trim().parse::<i64>().ok()).unwrap_or(d);
        let s = |k: &str| raw.get(k).cloned().unwrap_or_default();
        // ko.i(): difficulty 를 0..3 으로 자른다
        let difficulty = i("difficulty", 1).clamp(0, 3) as u8;
        // ko.i(): (값 + 8) / 16 × 16 → ns.a(…, 64, 256)
        let bh = i("max-build-height", 256) as i32;
        let build_limit = ((bh + 8) / 16 * 16).clamp(64, 256);
        // ko.aI(): 1..29999984
        let max_world_size = (i("max-world-size", 29999984) as i32).clamp(1, 29999984);
        // adp.a(int) getByID: 모르는 값이면 SURVIVAL — 정품 adp.a(int) 는 a(NOT_SET)…e 중 id 가 같은 것, 없으면 b(SURVIVAL)
        let gm = i("gamemode", 0);
        let gamemode = if (0..=3).contains(&gm) { gm as u8 } else { 0 };
        Props {
            dedicated: true,
            spawn_animals: b("spawn-animals", true),
            spawn_npcs: b("spawn-npcs", true),
            spawn_monsters: b("spawn-monsters", true),
            pvp: b("pvp", true),
            allow_flight: b("allow-flight", false),
            allow_nether: b("allow-nether", true),
            command_blocks: b("enable-command-block", false),
            spawn_protection: i("spawn-protection", 16) as i32,
            build_limit,
            max_world_size,
            force_gamemode: b("force-gamemode", false),
            gamemode: Some(gamemode),
            difficulty: Some(difficulty),
            announce_achievements: b("announce-player-achievements", true),
            resource_pack: s("resource-pack"),
            resource_pack_hash: s("resource-pack-hash"),
            max_tick_time: i("max-tick-time", 60_000),
            op_level: i("op-permission-level", 4) as i32,
            white_list: Some(b("white-list", false)),
            broadcast_console: b("broadcast-console-to-ops", true),
            broadcast_rcon: b("broadcast-rcon-to-ops", true),
            idle_timeout: i("player-idle-timeout", 0) as i32,
            file: None,
            ver: raw.get("eklise-version").and_then(|v| crate::ver::SrvVer::from_name(v)).unwrap_or_default(),
            raw,
        }
    }

    /// ---- isdpack ---- 1.13+ function-permission-level (DedicatedServerProperties functionPermissionLevel, 기본 2) — 함수 줄을 읽을 권한 (vw.g)
    pub fn function_permission_level(&self) -> i32 {
        self.raw.get("function-permission-level").and_then(|v| v.trim().parse::<i32>().ok()).unwrap_or(2)
    }

    /// 파일 읽기 (kl 생성자: 없으면 kl.a() generateNewProperties). 정품처럼 빠진 키는 기본값으로 채워 다시 쓴다
    pub fn load(path: impl Into<PathBuf>) -> std::io::Result<Props> {
        let path = path.into();
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let raw = parse(&text);
        let mut p = Props::from_map(raw);
        p.file = Some(path);
        p.write_defaults()?;
        Ok(p)
    }

    /// kl.a(키, 기본) 가 없는 키를 넣고 kl.b() 로 저장하는 것 — 여기선 한 번에
    fn write_defaults(&mut self) -> std::io::Result<()> {
        let defaults = defaults();
        let mut changed = false;
        for (k, v) in defaults.iter() {
            if !self.raw.contains_key(*k) {
                self.raw.insert(k.to_string(), v.to_string());
                changed = true;
            }
        }
        // ko.i() 가 다시 쓰는 값: difficulty 자르기·max-build-height 맞춤
        for (k, v) in [("difficulty", self.difficulty.unwrap_or(1).to_string()), ("max-build-height", self.build_limit.to_string())] {
            if self.raw.get(k) != Some(&v) {
                self.raw.insert(k.into(), v);
                changed = true;
            }
        }
        if changed {
            self.save()?;
        }
        Ok(())
    }

    /// kl.a(키, 값) + kl.b() — /whitelist on·off (kn.a(boolean)), /setidletimeout (ko.d(int))
    pub fn set(&mut self, key: &str, value: &str) {
        self.raw.insert(key.into(), value.into());
        match key {
            "white-list" => self.white_list = Some(value == "true"),
            "player-idle-timeout" => self.idle_timeout = value.parse().unwrap_or(0),
            _ => {}
        }
        if let Err(e) = self.save() {
            eprintln!("[isrv] server.properties 저장 실패: {e}");
        }
    }

    pub fn save(&self) -> std::io::Result<()> {
        let Some(path) = &self.file else { return Ok(()) };
        let old = std::fs::read_to_string(path).unwrap_or_default();
        let mut out = String::new();
        let mut done = std::collections::HashSet::new();
        if old.is_empty() {
            out.push_str("#Minecraft server properties\n");
        }
        for line in old.lines() {
            let t = line.trim_start();
            if t.starts_with('#') || t.starts_with('!') || t.is_empty() {
                out.push_str(line);
                out.push('\n');
                continue;
            }
            match split_kv(t) {
                Some((k, _)) if self.raw.contains_key(&k) => {
                    out.push_str(&format!("{k}={}\n", escape(&self.raw[&k])));
                    done.insert(k);
                }
                _ => {
                    out.push_str(line);
                    out.push('\n');
                }
            }
        }
        let mut rest: Vec<&String> = self.raw.keys().filter(|k| !done.contains(*k)).collect();
        rest.sort();
        for k in rest {
            out.push_str(&format!("{k}={}\n", escape(&self.raw[k])));
        }
        std::fs::write(path, out)
    }

    /// ko.i(): level-seed — 비었으면 무작위, 정수면 그 값(0 이면 무작위), 아니면 String.hashCode
    pub fn seed(&self, random: i64) -> i64 {
        let s = self.raw.get("level-seed").map(String::as_str).unwrap_or("");
        if s.is_empty() {
            return random;
        }
        match s.parse::<i64>() {
            Ok(0) => random,
            Ok(v) => v,
            Err(_) => java_hash(s) as i64,
        }
    }

    /// ko.i(): level-type → adr.a(이름) (대소문자 무시, 모르면 adr.b DEFAULT) — isrv 생성기 이름으로
    pub fn level_type(&self) -> String {
        let t = self.raw.get("level-type").map(|s| s.to_ascii_lowercase()).unwrap_or_default();
        match t.as_str() {
            "flat" => "flat",
            "largebiomes" => "largeBiomes",
            "amplified" => "amplified",
            // 1.7.10 ahm(WorldType)에는 CUSTOMIZED 가 없다 → ahm.a(String) 이 모르면 DEFAULT
            "customized" if self.ver == crate::ver::SrvVer::V1_7_10 => "default",
            "customized" => "customized",
            "default_1_1" => "default_1_1",
            _ => "default",
        }
        .to_string()
    }

    pub fn str(&self, k: &str) -> Option<&str> {
        self.raw.get(k).map(String::as_str)
    }
}

/// kl 이 처음 쓸 때 넣는 키들 (ko·kn 이 읽는 순서의 기본값)
fn defaults() -> Vec<(&'static str, String)> {
    vec![
        ("online-mode", "true".into()),
        ("server-ip", "".into()),
        ("spawn-animals", "true".into()),
        ("spawn-npcs", "true".into()),
        ("pvp", "true".into()),
        ("allow-flight", "false".into()),
        ("resource-pack", "".into()),
        ("resource-pack-hash", "".into()),
        ("motd", "A Minecraft Server".into()),
        ("force-gamemode", "false".into()),
        ("player-idle-timeout", "0".into()),
        ("difficulty", "1".into()),
        ("generate-structures", "true".into()),
        ("gamemode", "0".into()),
        ("server-port", "25565".into()),
        ("enable-query", "false".into()),
        ("enable-rcon", "false".into()),
        ("level-name", "world".into()),
        ("level-seed", "".into()),
        ("level-type", "DEFAULT".into()),
        ("generator-settings", "".into()),
        ("max-build-height", "256".into()),
        ("view-distance", "10".into()),
        ("max-players", "20".into()),
        ("white-list", "false".into()),
        ("hardcore", "false".into()),
        ("allow-nether", "true".into()),
        ("spawn-monsters", "true".into()),
        ("snooper-enabled", "true".into()),
        ("use-native-transport", "true".into()),
        ("enable-command-block", "false".into()),
        ("spawn-protection", "16".into()),
        ("op-permission-level", "4".into()),
        ("broadcast-rcon-to-ops", "true".into()),
        ("broadcast-console-to-ops", "true".into()),
        ("announce-player-achievements", "true".into()),
        ("max-world-size", "29999984".into()),
        ("network-compression-threshold", "256".into()),
        ("max-tick-time", "60000".into()),
        // ---- lanmods ---- 月蝕 키: 접속자 모드 정책 (v6::Policy::from_props). `none` = 안 보냄 = 클라는 승인 모드만 (예전 그대로).
        // 기본으로 적어 두는 까닭: 서버 주인이 이 설정이 있다는 걸 파일에서 보게 (`allow-all` 로 바꾸면 모든 모드 허용, gameplay 는 뺌)
        ("v6.policy", "none".into()),
    ]
}

fn split_kv(l: &str) -> Option<(String, String)> {
    let i = l.find(['=', ':'])?;
    Some((l[..i].trim().to_string(), l[i + 1..].trim().to_string()))
}

/// java.util.Properties.load 의 간단판: 키=값 / 키:값, # ! 주석, \ 이스케이프 (\: \= \\ \n \t \uXXXX)
pub fn parse(text: &str) -> HashMap<String, String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with('!'))
        .filter_map(split_kv)
        .map(|(k, v)| (unescape(&k), unescape(&v)))
        .collect()
}

fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('u') => {
                let h: String = (0..4).filter_map(|_| it.next()).collect();
                if let Some(ch) = u32::from_str_radix(&h, 16).ok().and_then(char::from_u32) {
                    out.push(ch);
                }
            }
            Some(o) => out.push(o),
            None => {}
        }
    }
    out
}

fn escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace(':', "\\:").replace('=', "\\=")
}

/// java.lang.String.hashCode
pub fn java_hash(s: &str) -> i32 {
    s.encode_utf16().fold(0i32, |h, c| h.wrapping_mul(31).wrapping_add(c as i32))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dedicated_defaults_and_clamps() {
        let p = Props::dedicated();
        assert!(p.dedicated && p.pvp && !p.allow_flight && !p.command_blocks && p.spawn_protection == 16);
        assert_eq!((p.build_limit, p.max_world_size, p.op_level, p.max_tick_time), (256, 29999984, 4, 60000));
        let mut m = HashMap::new();
        m.insert("difficulty".to_string(), "9".to_string());
        m.insert("max-build-height".to_string(), "100".to_string());
        m.insert("max-world-size".to_string(), "0".to_string());
        m.insert("level-seed".to_string(), "hello".to_string());
        m.insert("level-type".to_string(), "FLAT".to_string());
        let p = Props::from_map(m);
        assert_eq!(p.difficulty, Some(3));
        // (100 + 8) / 16 × 16 = 96
        assert_eq!(p.build_limit, 96);
        assert_eq!(p.max_world_size, 1);
        // "hello".hashCode() = 99162322
        assert_eq!(p.seed(5), 99162322);
        assert_eq!(p.level_type(), "flat");
        let i = Props::integrated();
        assert!(!i.dedicated && i.allow_flight && i.command_blocks && i.spawn_protection == 0);
    }

    #[test]
    fn load_writes_missing_defaults_and_set_rewrites() {
        let dir = crate::scratch().join(format!("props-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("server.properties");
        std::fs::write(&f, "# mine\npvp=false\nmotd=hi\\: there\n").unwrap();
        let mut p = Props::load(&f).unwrap();
        assert!(!p.pvp);
        assert_eq!(p.str("motd"), Some("hi: there"));
        let t = std::fs::read_to_string(&f).unwrap();
        assert!(t.starts_with("# mine\npvp=false\n"), "{t}");
        assert!(t.contains("spawn-protection=16\n") && t.contains("max-tick-time=60000\n"));
        assert!(t.contains("v6.policy=none\n"), "lanmods: 모드 정책 자리가 파일에 보여야 한다 {t}");
        assert_eq!(crate::v6::Policy::from_props(&p).unwrap(), None, "기본 none = 정책 안 보냄 (예전 그대로)");
        p.set("white-list", "true");
        let back = Props::load(&f).unwrap();
        assert_eq!(back.white_list, Some(true));
        assert_eq!(back.str("motd"), Some("hi: there"));
    }
}

/// server.properties 값이 실제 동작을 바꾸는지 (각 항목의 정품 갈래)
#[cfg(test)]
mod hook_tests {
    use crate::conn::Msg;
    use crate::server::Server;

    fn srv(tag: &str) -> (Server, Vec<std::sync::mpsc::Receiver<Msg>>) {
        let mut s = crate::randtick::tests::overworld(tag);
        s.mobs.no_natural = true;
        let a = crate::randtick::tests::add_player(&mut s, 0.5, 4.0, 0.5);
        let b = crate::randtick::tests::add_player(&mut s, 1.5, 4.0, 0.5);
        (s, vec![a, b])
    }

    fn closed(rx: &std::sync::mpsc::Receiver<Msg>) -> Option<String> {
        rx.try_iter().find_map(|m| match m {
            Msg::Close(b) => Some(String::from_utf8_lossy(&b).to_string()),
            _ => None,
        })
    }

    /// lf.a(ow, float)·lf.a(wn): pvp 꺼짐 → 주먹 피해 없음, 켬 → 들어감. 같은 팀 friendlyFire 꺼짐도 막음
    #[test]
    fn pvp_and_friendly_fire() {
        let (mut s, _rx) = srv("props-pvp");
        s.props.pvp = false;
        let t = s.players[1].eid;
        crate::tick::use_entity(&mut s, 0, t, 1);
        assert_eq!(s.players[1].health, 20.0, "pvp=false");
        s.props.pvp = true;
        let mut team = crate::scoreboard::Team::new("red");
        team.friendly_fire = false;
        team.players = vec![s.players[0].name.clone(), s.players[1].name.clone()];
        s.scoreboard.teams.push(team);
        crate::tick::use_entity(&mut s, 0, t, 1);
        assert_eq!(s.players[1].health, 20.0, "같은 팀 friendlyFire 꺼짐");
        s.scoreboard.teams.clear();
        crate::tick::use_entity(&mut s, 0, t, 1);
        assert!(s.players[1].health < 20.0, "pvp=true");
    }

    /// lf.bQ: 접속·리스폰 60틱 동안 outOfWorld 말고는 안 받음. 전용 + pvp 면 낙하는 뚫음
    #[test]
    fn spawn_invulnerability() {
        let (mut s, _rx) = srv("props-invuln");
        s.players[0].spawn_invuln = 60;
        assert!(crate::tick::hurt_ex(&mut s, 0, 3.0, "{\"translate\":\"death.attack.generic\"}", false).is_none());
        assert!(crate::tick::hurt_ex(&mut s, 0, 3.0, "{\"translate\":\"death.attack.fall\"}", false).is_none(), "통합 서버는 낙하도 막음");
        s.props.dedicated = true;
        assert!(crate::tick::hurt_ex(&mut s, 0, 3.0, "{\"translate\":\"death.attack.fall\"}", false).is_some(), "전용 + pvp: 낙하는 들어감");
        s.players[1].spawn_invuln = 60;
        assert!(crate::tick::hurt_ex(&mut s, 1, 3.0, "{\"translate\":\"death.attack.outOfWorld\"}", false).is_some());
    }

    /// le.a(pk): spawn-animals·spawn-npcs 꺼짐이면 들어오자마자 죽음 (청크에서 읽은 것은 그대로)
    #[test]
    fn spawn_animals_and_npcs() {
        let (mut s, _rx) = srv("props-spawn");
        s.props.spawn_animals = false;
        s.props.spawn_npcs = false;
        use crate::mob::{Kind, Mob};
        let cow = crate::mob::add(&mut s, Mob::new(Kind::Cow, 3.0, 4.0, 3.0, 1));
        let sq = crate::mob::add(&mut s, Mob::new(Kind::Squid, 3.0, 4.0, 3.0, 1));
        let vil = crate::mob::add(&mut s, Mob::new(Kind::Villager, 3.0, 4.0, 3.0, 1));
        let z = crate::mob::add(&mut s, Mob::new(Kind::Zombie, 3.0, 4.0, 3.0, 1));
        let has = |s: &Server, e: i32| s.mobs.list.iter().any(|m| m.eid == e);
        assert!(!has(&s, cow) && !has(&s, sq) && !has(&s, vil) && has(&s, z));
        let loaded = crate::mob::add_loaded(&mut s, Mob::new(Kind::Cow, 3.0, 4.0, 3.0, 1));
        assert!(has(&s, loaded));
    }

    /// ko.a(adm, cj, wn): 전용·op 목록 있음·op 아님·스폰 16칸 안 → 파기 시작·놓기 막힘. op 이면 됨
    #[test]
    fn spawn_protection_blocks_dig_and_place() {
        let (mut s, _rx) = srv("props-protect");
        s.props.dedicated = true;
        s.props.spawn_protection = 16;
        s.level.set_spawn(0, 4, 0);
        s.players[0].mode = 0;
        assert!(!crate::tick::protected(&s, 0, 2, 2), "op 목록이 비면 보호 없음");
        s.perms.ops.push(crate::perm::OpEntry { uuid: 999, name: "someone".into(), level: 4, bypass: false });
        assert!(crate::tick::protected(&s, 0, 2, 2) && crate::tick::protected(&s, 0, 16, -16) && !crate::tick::protected(&s, 0, 17, 0));
        let h = s.players[0].inv.held;
        s.players[0].inv.main[h] = Some(crate::proto::Item::new(1, 4, 0));
        crate::tick::place(&mut s, 0, 2, 3, 1, 1, (0.5, 1.0, 0.5));
        assert_eq!(s.world.get(2, 4, 1), 0, "보호 칸에 못 놓음");
        let (uuid, name) = (s.players[0].uuid, s.players[0].name.clone());
        s.perms.ops.push(crate::perm::OpEntry { uuid, name, level: 4, bypass: false });
        crate::tick::place(&mut s, 0, 2, 3, 1, 1, (0.5, 1.0, 0.5));
        assert_eq!(s.world.get(2, 4, 1) >> 4, 1, "op 은 놓음");
    }

    /// lm.a(ja) 408: max-build-height — y < 한계 − 1 이거나 (위 면 아님 && y < 한계)
    #[test]
    fn build_limit() {
        let (mut s, rx) = srv("props-height");
        s.props.build_limit = 6;
        s.players[0].mode = 1;
        let h = s.players[0].inv.held;
        s.players[0].inv.main[h] = Some(crate::proto::Item::new(1, 4, 0));
        // y 5 의 위 면: 5 < 6 − 1 거짓, 위 면 → build.tooHigh
        crate::tick::set_block_quiet(&mut s, 1, 5, 1, 1 << 4);
        crate::tick::place(&mut s, 0, 1, 5, 1, 1, (0.5, 1.0, 0.5));
        assert_eq!(s.world.get(1, 6, 1), 0);
        let said = rx[0].try_iter().any(|m| matches!(m, Msg::Packet(b) if String::from_utf8_lossy(&b).contains("build.tooHigh")));
        assert!(said, "build.tooHigh 채팅");
        // y 4 의 위 면: 4 < 5 → 놓음
        crate::tick::set_block_quiet(&mut s, 1, 4, 2, 1 << 4);
        crate::tick::place(&mut s, 0, 1, 4, 2, 1, (0.5, 1.0, 0.5));
        assert_eq!(s.world.get(1, 5, 2) >> 4, 1);
    }

    /// lm.a(ip) 277-286: allow-flight 꺼짐이면 둘레(0.0625, 아래 0.55)에 블록 없는 이동 패킷 81번째에 킥
    #[test]
    fn floating_kick() {
        let (mut s, rx) = srv("props-float");
        s.players[0].mode = 0;
        s.players[0].y = 40.0;
        for _ in 0..200 {
            assert!(!s.float_check(0), "통합 서버(allow-flight 참)는 안 셈");
        }
        s.props.allow_flight = false;
        for k in 1..=80 {
            assert!(!s.float_check(0), "{k}번째");
        }
        assert!(s.float_check(0), "81번째 킥");
        let why = closed(&rx[0]).unwrap_or_default();
        assert!(why.contains("Flying is not enabled on this server"), "{why}");
        // 땅 바로 위 (아래로 0.55 안에 잔디)면 0 으로
        s.players[1].mode = 0;
        s.players[1].y = 4.5;
        for _ in 0..100 {
            assert!(!s.float_check(1));
        }
        assert_eq!(s.players[1].float_ticks, 0);
    }

    /// adc.a(adm): enable-command-block 꺼짐이면 실행 안 하고 SuccessCount 0
    #[test]
    fn command_block_disabled() {
        let (mut s, _rx) = srv("props-cmdblock");
        crate::tick::set_block_quiet(&mut s, 3, 4, 3, 137 << 4);
        let mut c = crate::commandblock::default_tile(3, 4, 3);
        c.set("Command", crate::nbt::Tag::Str("setblock 3 6 3 stone".into()));
        crate::tile::put_nbt(&mut s, 3, 4, 3, c);
        s.props.command_blocks = false;
        crate::commandblock::run(&mut s, 3, 4, 3);
        assert_eq!(s.world.get(3, 6, 3), 0);
        assert_eq!(crate::commandblock::comparator(&s, 3, 4, 3), 0);
        s.props.command_blocks = true;
        crate::commandblock::run(&mut s, 3, 4, 3);
        assert_eq!(s.world.get(3, 6, 3) >> 4, 1);
    }

    /// mv.a: announce-player-achievements 꺼짐이면 채팅 알림 없음 (업적 자체는 얻음)
    #[test]
    fn achievement_announce() {
        let (mut s, rx) = srv("props-ach");
        s.props.announce_achievements = false;
        crate::achievement::trigger(&mut s, 0, "openInventory");
        assert!(crate::stats::get(&s.players[0].stats, "achievement.openInventory") > 0);
        let said = rx[1].try_iter().any(|m| matches!(m, Msg::Packet(b) if String::from_utf8_lossy(&b).contains("chat.type.achievement")));
        assert!(!said);
    }
}
