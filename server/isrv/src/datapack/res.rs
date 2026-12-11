//! ---- isdpack ---- 팩 하나의 파일 (정품 abj PackResources: abi FolderPackResources · abh FilePackResources(zip) · abm VanillaPackResources)
//! 와 여러 팩을 겹친 자원 관리자 (정품 ach ResourceManager = SimpleReloadableResourceManager + FallbackResourceManager: 위(뒤) 팩이 이김).
//! 내장 vanilla 팩은 파일이 없다 — 정품 jar 의 data/ 는 isrv 코드 표(조합법·노획물)와 data/tags1165.bin 으로 대신한다 (mod.rs).
//! ---- s1165b ---- 다만 발전 과제(`advancements/**`)는 이 PC 의 정품 1.16.5 jar 가 있으면 거기서 읽는다 (저장소엔 안 넣음) —
//! [`vanilla_jar`]. jar 가 없으면 정품 기본 발전 과제 없음 (예전과 같음).

use super::zip::Zip;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Clone)]
pub enum Files {
    /// 내장 vanilla (파일 없음)
    Builtin,
    Folder(PathBuf),
    Zip(Arc<Zip>),
}

/// ---- s1165b ---- 정품 1.16.5 jar (server.jar 또는 client.jar — 둘 다 data/minecraft/advancements 가 있다).
/// 찾는 차례: `ISRV_VANILLA_JAR` → `MC189RS_JAR_1165`(클라 레인과 같은 변수) → `vanilla-1.16.5/{server,client}.jar` (작업 폴더·실행 파일 폴더·~/mc189rs)
/// → 정품 런처 `.minecraft/versions/1.16.5/1.16.5.jar`. 시험(cfg test)은 `ISRV_VANILLA_JAR` 만 본다
pub fn vanilla_jar() -> Option<&'static Zip> {
    static J: std::sync::OnceLock<Option<Zip>> = std::sync::OnceLock::new();
    J.get_or_init(|| {
        let mut c: Vec<PathBuf> = Vec::new();
        if let Some(p) = std::env::var_os("ISRV_VANILLA_JAR") {
            c.push(PathBuf::from(p));
        }
        if !cfg!(test) {
            if let Some(p) = std::env::var_os("MC189RS_JAR_1165") {
                c.push(PathBuf::from(p));
            }
            let mut dirs: Vec<PathBuf> = vec![PathBuf::from(".")];
            if let Some(d) = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.to_path_buf())) {
                dirs.push(d);
            }
            let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from);
            if let Some(h) = &home {
                dirs.push(h.join("mc189rs"));
            }
            for d in dirs {
                for f in ["server.jar", "client.jar"] {
                    c.push(d.join("vanilla-1.16.5").join(f));
                }
            }
            c.extend(crate::jar1165::launcher_jar()); // ---- v1165fix ---- 月蝕 런처가 받은 jar
            if let Some(h) = &home {
                c.push(h.join(".minecraft/versions/1.16.5/1.16.5.jar"));
            }
            if let Some(a) = std::env::var_os("APPDATA") {
                c.push(PathBuf::from(a).join(".minecraft/versions/1.16.5/1.16.5.jar"));
            }
        }
        let z = c.into_iter().filter(|p| p.is_file()).find_map(|p| Zip::open(&p).filter(|z| z.find("data/minecraft/advancements/story/root.json").is_some()).inspect(|_| eprintln!("[isrv] 정품 1.16.5 발전 과제: {}", p.display())));
        if z.is_none() {
            eprintln!("[isrv] 정품 1.16.5 jar 없음 — 기본 발전 과제 없이 (月蝕 런처의 파일 받기가 vanilla-1.16.5/client.jar 를 받는다 · ISRV_VANILLA_JAR 로도 지정)");
        }
        z
    })
    .as_ref()
}

/// ---- s1165b ---- jar 의 발전 과제 경로 (ns 기준 "advancements/…json"). recipes/(표시 없는 조합법 열쇠)도 넣는다 — 정품은 다 하면
/// 보이는 것으로 쳐서 rt 에 싣는다 (vt.d: 자신을 다 했으면 표시가 없어도 보임, s1165b 대조로 확인)
fn jar_adv(name: &str) -> bool {
    name.starts_with("data/minecraft/advancements/") && name.ends_with(".json")
}

/// ---- mob1165 ---- 1.16 새 몹(mob/m16.rs) 의 `loot_tables/entities/<이름>.json` 인가 (1.8·1.12 몹 전리품은 isrv 내장 그대로)
fn jar_mob_loot(path: &str) -> bool {
    // 피글린 물물교환 표 (bet.i — cyq.ay gameplay/piglin_bartering)
    path == PIGLIN_BARTER || path.strip_prefix("loot_tables/entities/").and_then(|p| p.strip_suffix(".json")).is_some_and(|n| crate::mob::m16::by_name(n).is_some())
}

const PIGLIN_BARTER: &str = "loot_tables/gameplay/piglin_bartering.json";

/// ---- mob1165 ---- jar 에 있는 1.16 새 몹 전리품표 (ns 기준 경로)
fn jar_mob_loot_list() -> Vec<String> {
    let Some(z) = vanilla_jar() else { return vec![] };
    crate::mob::m16::LIST
        .iter()
        .map(|n| format!("loot_tables/entities/{}.json", n.name()))
        .chain(std::iter::once(PIGLIN_BARTER.to_string()))
        .filter(|p| z.find(&format!("data/minecraft/{p}")).is_some())
        .collect()
}

/// ---- s1165b ---- 정품 HashMap 자리 계산용: jar 의 발전 과제 수 (recipes/ 포함 — 정품 서버는 그것도 같은 표에 넣는다)
pub fn vanilla_adv_total() -> usize {
    vanilla_jar().map(|z| z.entries.iter().filter(|e| e.name.starts_with("data/minecraft/advancements/") && e.name.ends_with(".json")).count()).unwrap_or(0)
}

/// vk ResourceLocation 이름공간 글자 (a-z 0-9 _ - .)
pub fn valid_ns(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| matches!(c, 'a'..='z' | '0'..='9' | '_' | '-' | '.'))
}

/// vk 경로 글자 (a-z 0-9 / . _ -)
pub fn valid_path(s: &str) -> bool {
    s.chars().all(|c| matches!(c, 'a'..='z' | '0'..='9' | '/' | '.' | '_' | '-'))
}

impl Files {
    /// abg.a("pack.mcmeta") — 뿌리 파일
    pub fn root(&self, name: &str) -> Option<Vec<u8>> {
        match self {
            Files::Builtin => None,
            Files::Folder(d) => std::fs::read(d.join(name)).ok(),
            Files::Zip(z) => z.read(name),
        }
    }

    /// abj.a(abk.b) getNamespaces: data/ 아래 소문자 폴더 (대문자 섞이면 정품 abg.d 경고 후 버림)
    pub fn namespaces(&self, origin: &str) -> Vec<String> {
        let mut out = Vec::new();
        match self {
            Files::Builtin => out.push("minecraft".to_string()),
            Files::Folder(d) => {
                if let Ok(rd) = std::fs::read_dir(d.join("data")) {
                    for e in rd.flatten() {
                        if e.path().is_dir() {
                            let n = e.file_name().to_string_lossy().into_owned();
                            if n == n.to_lowercase() {
                                out.push(n);
                            } else {
                                eprintln!("[isrv] ResourcePack: ignored non-lowercase namespace: {n} in {origin}");
                            }
                        }
                    }
                }
            }
            Files::Zip(z) => {
                for e in &z.entries {
                    let mut it = e.name.split('/').filter(|s| !s.is_empty());
                    if it.next() == Some("data") {
                        if let Some(n) = it.next() {
                            if e.name.len() > "data/".len() + n.len() {
                                if n == n.to_lowercase() {
                                    if !out.iter().any(|x| x == n) {
                                        out.push(n.to_string());
                                    }
                                } else {
                                    eprintln!("[isrv] ResourcePack: ignored non-lowercase namespace: {n} in {origin}");
                                }
                            }
                        }
                    }
                }
            }
        }
        out.sort();
        out.dedup();
        out
    }

    /// abj.a(type, ns, dir, depth, filter) getResources: `data/<ns>/<dir>/**` 의 파일 이름(ns 기준 경로, 예 "functions/a/b.mcfunction").
    /// .mcmeta 는 뺀다. 경로 글자가 틀리면 정품처럼 vk 예외 → 기록하고 건너뜀
    pub fn list(&self, ns: &str, dir: &str, ext: &str) -> Vec<String> {
        let mut out = Vec::new();
        match self {
            Files::Builtin => {
                if ns == "minecraft" && ext == ".json" {
                    if dir == "advancements" {
                        // ---- s1165b ---- 정품 jar 에서
                        if let Some(z) = vanilla_jar() {
                            out = z.entries.iter().filter(|e| jar_adv(&e.name)).map(|e| e.name["data/minecraft/".len()..].to_string()).collect();
                            out.sort();
                        }
                    } else {
                        out = super::tags::vanilla_list(dir);
                        // ---- mob1165 ---- 1.16 새 몹 전리품표는 정품 jar 에서 (저장소엔 안 넣음)
                        if dir == "loot_tables" {
                            out.extend(jar_mob_loot_list());
                            out.sort();
                            out.dedup();
                        }
                    }
                }
            }
            Files::Folder(d) => {
                fn walk(p: &Path, rel: &str, ext: &str, ns: &str, out: &mut Vec<String>) {
                    let Ok(rd) = std::fs::read_dir(p) else { return };
                    let mut v: Vec<_> = rd.flatten().collect();
                    v.sort_by_key(|e| e.file_name());
                    for e in v {
                        let n = e.file_name().to_string_lossy().into_owned();
                        let path = e.path();
                        if path.is_dir() {
                            walk(&path, &format!("{rel}{n}/"), ext, ns, out);
                        } else if !n.ends_with(".mcmeta") && n.ends_with(ext) {
                            let full = format!("{rel}{n}");
                            if valid_path(&full) {
                                out.push(full);
                            } else {
                                eprintln!("[isrv] Non [a-z0-9/._-] character in path of location: {ns}:{full}");
                            }
                        }
                    }
                }
                walk(&d.join("data").join(ns).join(dir), &format!("{dir}/"), ext, ns, &mut out);
            }
            Files::Zip(z) => {
                let pre = format!("data/{ns}/{dir}/");
                for e in &z.entries {
                    if e.name.ends_with('/') || e.name.ends_with(".mcmeta") || !e.name.starts_with(&pre) || !e.name.ends_with(ext) {
                        continue;
                    }
                    let full = &e.name[format!("data/{ns}/").len()..];
                    if valid_path(full) {
                        out.push(full.to_string());
                    } else {
                        eprintln!("[isrv] Non [a-z0-9/._-] character in path of location: {ns}:{full}");
                    }
                }
                out.sort();
            }
        }
        out
    }

    /// abj.a(type, vk) getResource
    pub fn read(&self, ns: &str, path: &str) -> Option<Vec<u8>> {
        match self {
            Files::Builtin if ns == "minecraft" && path.starts_with("advancements/") => {
                let n = format!("data/minecraft/{path}");
                if jar_adv(&n) { vanilla_jar()?.read(&n) } else { None }
            }
            Files::Builtin if ns == "minecraft" && jar_mob_loot(path) => vanilla_jar()?.read(&format!("data/minecraft/{path}")),
            Files::Builtin => (ns == "minecraft").then(|| super::tags::vanilla_file(path)).flatten(),
            Files::Folder(d) => {
                let p = d.join("data").join(ns).join(path);
                // abi.a(File, String): 대소문자 다른 파일 이름(윈도 등)은 없는 것으로 — 정규 경로 끝이 같은지
                p.is_file().then(|| std::fs::read(&p).ok()).flatten()
            }
            Files::Zip(z) => z.read(&format!("data/{ns}/{path}")),
        }
    }
}

/// 켠 팩들을 겹친 자원 관리자 (아래 = 먼저, 위 = 뒤)
pub struct Manager<'a> {
    pub packs: Vec<(&'a str, &'a Files)>,
}

impl Manager<'_> {
    /// ach.a(dir, filter) listResources: 모든 팩의 (ns, 경로) 합집합 (정렬 — 정품 HashSet 순서는 미확인, 결과에 영향 없음)
    pub fn list(&self, dir: &str, ext: &str) -> Vec<(String, String)> {
        let mut out = std::collections::BTreeSet::new();
        for (id, f) in &self.packs {
            for ns in f.namespaces(id) {
                for p in f.list(&ns, dir, ext) {
                    out.insert((ns.clone(), p));
                }
            }
        }
        out.into_iter().collect()
    }

    /// ach.a(vk) getResource: 위 팩부터 찾아 첫 것 (그 팩 이름도)
    pub fn top(&self, ns: &str, path: &str) -> Option<(&str, Vec<u8>)> {
        self.packs.iter().rev().find_map(|(id, f)| f.read(ns, path).map(|b| (*id, b)))
    }

    /// ach.c(vk) getResources: 아래 팩부터 있는 것 모두
    pub fn all(&self, ns: &str, path: &str) -> Vec<(&str, Vec<u8>)> {
        self.packs.iter().filter_map(|(id, f)| f.read(ns, path).map(|b| (*id, b))).collect()
    }
}
