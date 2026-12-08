//! ---- mods v6 컨테이너 ---- 모드마다 작은 키-값 저장소 (import 모듈 `mc_store`, docs/lanes/mods-v6-container.md §저장소).
//!
//! - isrv: **세계마다** — `<세계>/gesshoku-store/<모드id>.kv`, 세계 저장(save_all) 때 바뀐 것만 쓴다 (임시 파일 + 이름 바꾸기).
//!   모드 파일 칸(`mc_srv.file_*`, `<세계>/gesshoku/<모드id>/`)과 폴더가 달라 모드가 이 파일을 직접 덮어쓸 수 없다.
//! - 클라: **이 컴퓨터에서 모드마다** — `~/.config/mc189rs/mods/<모드id>.kv` (v2 `config_set` 은 글자 1 KiB 값만이라 바이트 저장소를 따로 둔다).
//! - 같은 코드(이 파일)가 양쪽 한도·파일 형식을 정한다. 한도를 넘는 쓰기는 -1 이고 아무것도 안 바뀐다.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// 키 길이 1..=128 바이트
pub const KEY_MAX: usize = 128;
/// 값 하나 최대 256 KiB
pub const VALUE_MAX: usize = 256 << 10;
/// 모드 하나(세계 하나)의 키+값 합 최대 4 MiB
pub const TOTAL_MAX: usize = 4 << 20;
/// 키 수 최대
pub const KEYS_MAX: usize = 16384;

const MAGIC: &[u8; 6] = b"GSKV1\n";

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Store {
    map: BTreeMap<Vec<u8>, Vec<u8>>,
    used: usize,
    pub dirty: bool,
    path: Option<PathBuf>,
}

/// 세계 쪽 파일 자리
pub fn world_path(world: &Path, mod_id: &str) -> PathBuf {
    world.join("gesshoku-store").join(format!("{mod_id}.kv"))
}

impl Store {
    /// 파일에서 (없거나 깨졌으면 빈 저장소 — 깨진 파일은 `.bad` 로 옮겨 둔다)
    pub fn open(path: PathBuf) -> Store {
        let mut s = Store { path: Some(path.clone()), ..Default::default() };
        if let Ok(b) = std::fs::read(&path) {
            match decode(&b) {
                Some(m) => {
                    s.used = m.iter().map(|(k, v)| k.len() + v.len()).sum();
                    s.map = m;
                }
                None => {
                    eprintln!("[v6] 저장소 파일 {} 이 깨졌다 — .bad 로 옮기고 비운다", path.display());
                    let _ = std::fs::rename(&path, path.with_extension("kv.bad"));
                }
            }
        }
        s
    }

    /// 파일 없는 저장소 (시험)
    pub fn memory() -> Store {
        Store::default()
    }

    pub fn get(&self, k: &[u8]) -> Option<&[u8]> {
        self.map.get(k).map(|v| v.as_slice())
    }

    /// 쓰기: 한도 안이면 true
    pub fn set(&mut self, k: &[u8], v: &[u8]) -> bool {
        if k.is_empty() || k.len() > KEY_MAX || v.len() > VALUE_MAX {
            return false;
        }
        let old = self.map.get(k).map(|o| k.len() + o.len()).unwrap_or(0);
        if old == 0 && self.map.len() >= KEYS_MAX {
            return false;
        }
        let new_used = self.used - old + k.len() + v.len();
        if new_used > TOTAL_MAX {
            return false;
        }
        if self.map.get(k).is_some_and(|o| o.as_slice() == v) {
            return true;
        }
        self.map.insert(k.to_vec(), v.to_vec());
        self.used = new_used;
        self.dirty = true;
        true
    }

    pub fn del(&mut self, k: &[u8]) -> bool {
        match self.map.remove(k) {
            Some(v) => {
                self.used -= k.len() + v.len();
                self.dirty = true;
                true
            }
            None => false,
        }
    }

    /// 접두사로 시작하는 키들 (정렬 순서): u16le 길이 + 키 바이트를 이어 붙인 것
    pub fn keys(&self, prefix: &[u8]) -> Vec<u8> {
        let mut o = Vec::new();
        for k in self.map.keys().filter(|k| k.starts_with(prefix)) {
            o.extend((k.len() as u16).to_le_bytes());
            o.extend(k);
        }
        o
    }

    pub fn used(&self) -> usize {
        self.used
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    /// 바뀌었으면 파일로 (임시 파일 → 이름 바꾸기)
    pub fn save(&mut self) -> std::io::Result<()> {
        if !self.dirty {
            return Ok(());
        }
        let Some(p) = self.path.clone() else {
            self.dirty = false;
            return Ok(());
        };
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d)?;
        }
        let tmp = p.with_extension("kv.tmp");
        std::fs::write(&tmp, encode(&self.map))?;
        std::fs::rename(&tmp, &p)?;
        self.dirty = false;
        Ok(())
    }
}

fn encode(m: &BTreeMap<Vec<u8>, Vec<u8>>) -> Vec<u8> {
    let mut o = Vec::with_capacity(16 + m.iter().map(|(k, v)| k.len() + v.len() + 6).sum::<usize>());
    o.extend(MAGIC);
    o.extend((m.len() as u32).to_le_bytes());
    for (k, v) in m {
        o.extend((k.len() as u16).to_le_bytes());
        o.extend(k);
        o.extend((v.len() as u32).to_le_bytes());
        o.extend(v);
    }
    o
}

fn decode(b: &[u8]) -> Option<BTreeMap<Vec<u8>, Vec<u8>>> {
    let rest = b.strip_prefix(MAGIC)?;
    let n = u32::from_le_bytes(rest.get(0..4)?.try_into().ok()?) as usize;
    if n > KEYS_MAX {
        return None;
    }
    let mut p = 4;
    let mut m = BTreeMap::new();
    let mut total = 0;
    for _ in 0..n {
        let kl = u16::from_le_bytes(rest.get(p..p + 2)?.try_into().ok()?) as usize;
        p += 2;
        let k = rest.get(p..p + kl)?.to_vec();
        p += kl;
        let vl = u32::from_le_bytes(rest.get(p..p + 4)?.try_into().ok()?) as usize;
        p += 4;
        let v = rest.get(p..p + vl)?.to_vec();
        p += vl;
        if k.is_empty() || k.len() > KEY_MAX || v.len() > VALUE_MAX {
            return None;
        }
        total += k.len() + v.len();
        m.insert(k, v);
    }
    (p == rest.len() && total <= TOTAL_MAX).then_some(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 한도와_파일_왕복() {
        let d = crate::scratch().join(format!("v6store-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let p = world_path(&d, "disk");
        let mut s = Store::open(p.clone());
        assert!(s.is_empty());
        assert!(s.set(b"disk/1", b"hello"));
        assert!(s.set(b"quest", &[0, 1, 2]));
        assert!(!s.set(b"", b"x"), "빈 키");
        assert!(!s.set(&[b'k'; KEY_MAX + 1], b"x"), "긴 키");
        assert!(!s.set(b"big", &vec![0; VALUE_MAX + 1]), "큰 값");
        assert_eq!(s.used(), 6 + 5 + 5 + 3);
        // 합 한도: 256 KiB 값 15 개 + 하나 더면 4 MiB 를 넘는다
        for k in 0..15 {
            assert!(s.set(format!("f{k:02}").as_bytes(), &vec![7; VALUE_MAX]), "{k}");
        }
        assert!(!s.set(b"f15", &vec![7; VALUE_MAX]), "4 MiB 넘음");
        assert!(s.get(b"f15").is_none(), "실패한 쓰기는 아무것도 안 바꿈");
        assert!(s.del(b"f00") && !s.del(b"f00"));
        assert!(s.set(b"f15", &vec![7; VALUE_MAX]), "지운 만큼 다시 들어감");
        let keys = s.keys(b"disk/");
        assert_eq!(keys, [&6u16.to_le_bytes()[..], b"disk/1"].concat());
        s.save().unwrap();
        assert!(!s.dirty);
        let t = Store::open(p.clone());
        assert_eq!(t.get(b"disk/1"), Some(&b"hello"[..]));
        assert_eq!(t.get(b"quest"), Some(&[0u8, 1, 2][..]));
        assert_eq!(t.used(), s.used());
        assert_eq!(t.len(), s.len());
        // 깨진 파일 → 빈 저장소, .bad 로 보존
        std::fs::write(&p, b"GSKV1\n\xff\xff").unwrap();
        let u = Store::open(p.clone());
        assert!(u.is_empty());
        assert!(p.with_extension("kv.bad").exists());
        let _ = std::fs::remove_dir_all(&d);
    }
}
