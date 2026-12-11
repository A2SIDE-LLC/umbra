//! ---- mods v7b ---- 모델팩 읽기 (docs/lanes/mods-v7-render.md §3.6) — 모드 전용 폴더 안 zip/jar 를 **읽기 전용**으로. (rtmpack: 클라 src/mods/pack.rs 에서 옮김 — 클라 mc_draw3·서버 mc_srv_pack 공용)
//!
//! - 폴더 = `<모드 폴더>/packs/<모드 id>/`. 이름 하나만 받는다(경로 구분자·`..`·숨김 이름 금지), 확장자 zip/jar.
//! - 심링크는 따라가지 않는다: 폴더 사슬(`packs`·`<id>`)도, 파일도 `symlink_metadata` 로 일반 파일/폴더인지 보고,
//!   리눅스에서는 `O_NOFOLLOW` 로 연다. 연 뒤 fstat 으로 다시 일반 파일·크기 상한을 본다.
//! - 압축 폭탄: 항목 읽기는 풀린 크기 상한(선언 크기 + 실제 읽기 `take`)으로 자른다.

use std::fs::File;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};

pub const MAX_PACK_BYTES: u64 = 1 << 30;
pub const MAX_ENTRIES: usize = 100_000;
pub const MAX_ENTRY_BYTES: u64 = 64 << 20;
pub const MAX_OPEN: usize = 8;

/// 모드 하나의 팩 폴더
pub fn dir_of(mods_dir: &Path, mod_id: &str) -> PathBuf {
    mods_dir.join("packs").join(mod_id)
}

/// 팩 파일 이름 검사: 이름 하나, 확장자 zip/jar
pub fn name_ok(name: &str) -> bool {
    let l = name.to_ascii_lowercase();
    !name.is_empty()
        && name.len() <= 255
        && !name.starts_with('.')
        && !name.contains(['/', '\\', '\0', ':'])
        && name != ".."
        && (l.ends_with(".zip") || l.ends_with(".jar"))
}

/// 경로가 심링크가 아닌 진짜 폴더인가
fn real_dir(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_dir())
}

/// 팩 폴더가 있고 사슬에 심링크가 없으면 그 경로
fn safe_dir(mods_dir: &Path, mod_id: &str) -> Option<PathBuf> {
    let packs = mods_dir.join("packs");
    let d = packs.join(mod_id);
    (real_dir(&packs) && real_dir(&d)).then_some(d)
}

/// 폴더 안 zip/jar 일반 파일 이름 (정렬)
pub fn list(mods_dir: &Path, mod_id: &str) -> Vec<String> {
    let Some(d) = safe_dir(mods_dir, mod_id) else { return Vec::new() };
    let mut v: Vec<String> = std::fs::read_dir(&d)
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .filter(|e| e.file_type().is_ok_and(|t| t.is_file())) // DirEntry::file_type 은 심링크를 따라가지 않는다
                .filter_map(|e| e.file_name().into_string().ok())
                .filter(|n| name_ok(n))
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

/// 열린 팩
pub struct Pack {
    pub name: String,
    /// ---- kaiz-eng ---- R3: BufReader 로 zip 중앙 디렉터리·항목 읽기의 자잘한 read 시스템콜을 줄인다
    zip: zip::ZipArchive<BufReader<File>>,
}

fn open_nofollow(p: &Path) -> std::io::Result<File> {
    let mut o = std::fs::OpenOptions::new();
    o.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.custom_flags(libc::O_NOFOLLOW);
    }
    o.open(p)
}

impl Pack {
    pub fn open(mods_dir: &Path, mod_id: &str, name: &str) -> Result<Pack, String> {
        if !name_ok(name) {
            return Err(format!("팩 이름 `{name}` 은 안 된다 (이름 하나, .zip/.jar)"));
        }
        let d = safe_dir(mods_dir, mod_id).ok_or("팩 폴더가 없다 (또는 심링크)")?;
        let p = d.join(name);
        let lm = std::fs::symlink_metadata(&p).map_err(|e| format!("팩 `{name}`: {e}"))?;
        if !lm.file_type().is_file() {
            return Err(format!("팩 `{name}` 은 일반 파일이 아니다 (심링크·폴더 금지)"));
        }
        let f = open_nofollow(&p).map_err(|e| format!("팩 `{name}` 열기: {e}"))?;
        let m = f.metadata().map_err(|e| e.to_string())?;
        if !m.is_file() {
            return Err(format!("팩 `{name}` 은 일반 파일이 아니다"));
        }
        if m.len() > MAX_PACK_BYTES {
            return Err(format!("팩 `{name}` 이 너무 크다 ({} B)", m.len()));
        }
        let zip = zip::ZipArchive::new(BufReader::with_capacity(64 * 1024, f)).map_err(|e| format!("팩 `{name}` zip 오류: {e}"))?;
        if zip.len() > MAX_ENTRIES {
            return Err(format!("팩 `{name}` 항목이 너무 많다 ({})", zip.len()));
        }
        Ok(Pack { name: name.to_string(), zip })
    }

    /// prefix 로 시작하는 항목 이름 (zip 순서, 폴더 항목 뺌)
    pub fn find(&self, prefix: &str) -> Vec<String> {
        // zip 9: 이름 읽기가 Result (깨진 이름은 뺀다)
        self.zip.file_names().filter_map(Result::ok).filter(|n| n.starts_with(prefix) && !n.ends_with('/')).map(|n| n.to_string()).collect()
    }

    /// 항목 크기 (없으면 None)
    pub fn size(&mut self, path: &str) -> Option<u64> {
        self.zip.by_name(path).ok().map(|e| e.size())
    }

    /// 항목 전체 (풀린 크기 상한 `cap`)
    pub fn read(&mut self, path: &str, cap: u64) -> Result<Vec<u8>, String> {
        let cap = cap.min(MAX_ENTRY_BYTES);
        let mut e = self.zip.by_name(path).map_err(|_| format!("팩에 `{path}` 이 없다"))?;
        if e.is_dir() {
            return Err(format!("`{path}` 은 폴더"));
        }
        if e.size() > cap {
            return Err(format!("`{path}` 이 너무 크다 ({} B > {cap})", e.size()));
        }
        let mut buf = Vec::with_capacity(e.size() as usize);
        (&mut e).take(cap + 1).read_to_end(&mut buf).map_err(|x| format!("`{path}` 읽기: {x}"))?;
        if buf.len() as u64 > cap {
            return Err(format!("`{path}` 풀린 크기가 상한을 넘는다"));
        }
        Ok(buf)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("mc189-pack-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("packs").join("m")).unwrap();
        d
    }

    fn zip_bytes(items: &[(&str, &[u8])]) -> Vec<u8> {
        let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (n, b) in items {
            w.start_file(*n, zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated)).unwrap();
            w.write_all(b).unwrap();
        }
        w.finish().unwrap().into_inner()
    }

    #[test]
    fn 이름_검사() {
        assert!(name_ok("RTM.jar") && name_ok("pack 1.zip"));
        for bad in ["", "../x.zip", "a/b.zip", "a\\b.zip", ".hid.zip", "x.txt", "x.zipx", "c:x.zip"] {
            assert!(!name_ok(bad), "{bad}");
        }
    }

    #[test]
    fn 목록·열기·찾기·읽기() {
        let d = tmp("ok");
        std::fs::write(d.join("packs/m/a.zip"), zip_bytes(&[("assets/minecraft/models/x.obj", b"v 0.0 0.0 0.0\n"), ("json/t.json", b"{}")])).unwrap();
        std::fs::write(d.join("packs/m/notes.txt"), b"x").unwrap();
        assert_eq!(list(&d, "m"), vec!["a.zip".to_string()]);
        assert!(list(&d, "other").is_empty(), "다른 모드 폴더는 없음");
        let mut p = Pack::open(&d, "m", "a.zip").unwrap();
        assert_eq!(p.find("assets/"), vec!["assets/minecraft/models/x.obj".to_string()]);
        assert_eq!(p.size("json/t.json"), Some(2));
        assert_eq!(p.read("json/t.json", 100).unwrap(), b"{}");
        assert!(p.read("json/t.json", 1).is_err(), "상한");
        assert!(p.read("nope", 100).is_err());
        assert!(Pack::open(&d, "m", "../m/a.zip").is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[cfg(unix)]
    #[test]
    fn 심링크는_거부() {
        let d = tmp("ln");
        let real = d.join("real.zip");
        std::fs::write(&real, zip_bytes(&[("a", b"1")])).unwrap();
        std::os::unix::fs::symlink(&real, d.join("packs/m/l.zip")).unwrap();
        assert!(list(&d, "m").is_empty(), "목록에 심링크 없음");
        assert!(Pack::open(&d, "m", "l.zip").is_err());
        // 폴더가 심링크인 경우
        let d2 = tmp("ln2");
        std::fs::remove_dir_all(d2.join("packs/m")).unwrap();
        std::os::unix::fs::symlink(d.join("packs/m"), d2.join("packs/m")).unwrap();
        std::fs::write(d.join("packs/m/b.zip"), zip_bytes(&[("a", b"1")])).unwrap();
        assert!(list(&d2, "m").is_empty());
        assert!(Pack::open(&d2, "m", "b.zip").is_err());
        let _ = std::fs::remove_dir_all(&d);
        let _ = std::fs::remove_dir_all(&d2);
    }

    #[test]
    fn 압축_폭탄은_상한에서_자른다() {
        let d = tmp("bomb");
        let big = vec![0u8; 3 << 20];
        std::fs::write(d.join("packs/m/b.zip"), zip_bytes(&[("big", &big)])).unwrap();
        let mut p = Pack::open(&d, "m", "b.zip").unwrap();
        assert!(p.read("big", 1 << 20).is_err());
        assert_eq!(p.read("big", 4 << 20).unwrap().len(), 3 << 20);
        let _ = std::fs::remove_dir_all(&d);
    }
}
