//! ---- wg1165 ---- 정품 1.16.5 jar 에서 구조물 틀(data/minecraft/structures/*.nbt)을 실행 중에 읽는다.
//! 틀은 저장소에 넣지 않는다 (정품 에셋). jar 가 없으면 틀 구조물(난파선 …)은 건너뛴다.
//!
//! 찾는 차례: 환경 MC189RS_JAR_1165 → ./vanilla-1.16.5/server.jar → ./vanilla-1.16.5/client.jar → ./server1165.jar
//!          → 月蝕 런처가 받은 `<게임 폴더>/vanilla-1.16.5/client.jar` → ~/.minecraft/versions/1.16.5/1.16.5.jar (클라 jar 에도 data/ 가 들어 있다)

use flate2::read::{DeflateDecoder, GzDecoder};
use std::collections::HashMap;
use std::io::Read;
use std::path::PathBuf;

fn candidates() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Ok(p) = std::env::var("MC189RS_JAR_1165") {
        v.push(PathBuf::from(p));
    }
    v.push(PathBuf::from("vanilla-1.16.5/server.jar"));
    v.push(PathBuf::from("vanilla-1.16.5/client.jar"));
    v.push(PathBuf::from("server1165.jar"));
    v.extend(launcher_jar());
    if let Ok(h) = std::env::var("HOME") {
        v.push(PathBuf::from(h).join(".minecraft/versions/1.16.5/1.16.5.jar"));
    }
    v
}

/// ---- v1165fix ---- 月蝕 런처가 Mojang 에서 받아 두는 1.16.5 client.jar (런처 download.rs plan_extra → `<게임 폴더>/vanilla-1.16.5/client.jar`).
/// (런처는 게임을 게임 폴더에서 띄우므로 보통은 앞의 상대 경로 `vanilla-1.16.5/client.jar` 로 먼저 찾는다)
pub fn launcher_jar() -> Vec<PathBuf> {
    launcher_jar_of("1.16.5")
}

/// ---- v1165fix ---- 月蝕 런처가 받은 `<게임 폴더 기본값>/vanilla-<판>/client.jar`. 게임 폴더 기본값 = 클라 paths::gesshoku_dir 와 같은 규칙:
/// 윈도우 `%APPDATA%\Gesshoku`, 그 밖 `$XDG_DATA_HOME/gesshoku` > `~/.local/share/gesshoku`
pub fn launcher_jar_of(ver: &str) -> Vec<PathBuf> {
    let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    let base = if cfg!(windows) { var("APPDATA").map(|a| a.join("Gesshoku")) } else { var("XDG_DATA_HOME").or_else(|| var("HOME").map(|h| h.join(".local").join("share"))).map(|d| d.join("gesshoku")) };
    base.map(|b| b.join(format!("vanilla-{ver}")).join("client.jar")).into_iter().collect()
}

/// zip 중앙 목록: 이름 → (압축 방식, 압축 크기, 지역 머리 자리)
struct Jar {
    bytes: Vec<u8>,
    dir: HashMap<String, (u16, usize, usize)>,
}

fn u16le(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?))
}
fn u32le(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?))
}

impl Jar {
    fn open(p: &PathBuf) -> Option<Jar> {
        let bytes = std::fs::read(p).ok()?;
        // 끝 머리 (EOCD) 찾기
        let n = bytes.len();
        let lo = n.saturating_sub(65557);
        let eocd = (lo..n.saturating_sub(21)).rev().find(|&i| u32le(&bytes, i) == Some(0x0605_4b50))?;
        let count = u16le(&bytes, eocd + 10)? as usize;
        let mut at = u32le(&bytes, eocd + 16)? as usize;
        let mut dir = HashMap::new();
        for _ in 0..count {
            if u32le(&bytes, at)? != 0x0201_4b50 {
                return None;
            }
            let method = u16le(&bytes, at + 10)?;
            let csize = u32le(&bytes, at + 20)? as usize;
            let nlen = u16le(&bytes, at + 28)? as usize;
            let elen = u16le(&bytes, at + 30)? as usize;
            let clen = u16le(&bytes, at + 32)? as usize;
            let local = u32le(&bytes, at + 42)? as usize;
            let name = String::from_utf8_lossy(bytes.get(at + 46..at + 46 + nlen)?).into_owned();
            if name.starts_with("data/minecraft/structures/") {
                dir.insert(name, (method, csize, local));
            }
            at += 46 + nlen + elen + clen;
        }
        if dir.is_empty() {
            return None;
        }
        Some(Jar { bytes, dir })
    }

    fn read(&self, name: &str) -> Option<Vec<u8>> {
        let &(method, csize, local) = self.dir.get(name)?;
        let b = &self.bytes;
        if u32le(b, local)? != 0x0403_4b50 {
            return None;
        }
        let nlen = u16le(b, local + 26)? as usize;
        let elen = u16le(b, local + 28)? as usize;
        let start = local + 30 + nlen + elen;
        let data = b.get(start..start + csize)?;
        let mut out = Vec::new();
        match method {
            0 => out.extend_from_slice(data),
            8 => {
                DeflateDecoder::new(data).read_to_end(&mut out).ok()?;
            }
            _ => return None,
        }
        Some(out)
    }
}

/// 한 번만: 찾은 jar 를 v116 틀 원천으로 넣는다. 찾으면 그 경로
pub fn install() -> Option<PathBuf> {
    use std::sync::OnceLock;
    static DONE: OnceLock<Option<PathBuf>> = OnceLock::new();
    DONE.get_or_init(|| {
        for p in candidates() {
            if let Some(j) = Jar::open(&p) {
                eprintln!("[wg1165] 구조물 틀: {} ({} 개)", p.display(), j.dir.len());
                isrv_worldgen::v116::template::set_source(Box::new(move |name: &str| {
                    let gz = j.read(&format!("data/minecraft/structures/{name}.nbt"))?;
                    let mut out = Vec::new();
                    GzDecoder::new(&gz[..]).read_to_end(&mut out).ok()?;
                    Some(out)
                }));
                return Some(p);
            }
        }
        eprintln!("[wg1165] 정품 1.16.5 jar 없음 — 틀 구조물(난파선 …)은 건너뜀 (MC189RS_JAR_1165 로 지정)");
        None
    })
    .clone()
}
