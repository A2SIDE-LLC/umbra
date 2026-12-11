//! ---- isdpack ---- 데이터팩 zip 읽기 (정품 abh FilePackResources 는 java.util.zip.ZipFile — 중앙 디렉터리로 항목을 찾는다).
//! 의존성 없이 flate2 로: 끝 레코드(EOCD) → 중앙 디렉터리 → 항목 이름·압축 방식(0 저장·8 deflate)·자리. ZIP64·암호화·여러 디스크는 안 읽는다 (미확인 — 정품은 읽음).

use std::io::Read;

pub struct Entry {
    pub name: String,
    method: u16,
    csize: usize,
    usize_: usize,
    local: usize,
}

pub struct Zip {
    data: Vec<u8>,
    pub entries: Vec<Entry>,
}

fn u16le(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?))
}
fn u32le(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?))
}

impl Zip {
    pub fn open(path: &std::path::Path) -> Option<Zip> {
        Zip::parse(std::fs::read(path).ok()?)
    }

    pub fn parse(data: Vec<u8>) -> Option<Zip> {
        // EOCD: 끝에서 22..22+65535 사이 PK\5\6
        let n = data.len();
        if n < 22 {
            return None;
        }
        let lo = n.saturating_sub(22 + 65535);
        let mut e = None;
        let mut i = n - 22;
        loop {
            if data[i..i + 4] == [0x50, 0x4B, 0x05, 0x06] {
                e = Some(i);
                break;
            }
            if i == lo {
                break;
            }
            i -= 1;
        }
        let e = e?;
        let count = u16le(&data, e + 10)? as usize;
        let mut p = u32le(&data, e + 16)? as usize;
        let mut entries = Vec::with_capacity(count);
        for _ in 0..count {
            if u32le(&data, p)? != 0x0201_4B50 {
                return None;
            }
            let flags = u16le(&data, p + 8)?;
            let method = u16le(&data, p + 10)?;
            let csize = u32le(&data, p + 20)? as usize;
            let usize_ = u32le(&data, p + 24)? as usize;
            let nl = u16le(&data, p + 28)? as usize;
            let xl = u16le(&data, p + 30)? as usize;
            let cl = u16le(&data, p + 32)? as usize;
            let local = u32le(&data, p + 42)? as usize;
            let raw = data.get(p + 46..p + 46 + nl)?;
            // 깃발 0x800 = UTF-8 이름. 아니면 CP437 — 정품 ZipFile 기본 문자셋은 UTF-8 이라 같게 읽는다
            let _ = flags;
            let name = String::from_utf8_lossy(raw).into_owned();
            entries.push(Entry { name, method, csize, usize_, local });
            p += 46 + nl + xl + cl;
        }
        Some(Zip { data, entries })
    }

    pub fn find(&self, name: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.name == name)
    }

    pub fn read(&self, name: &str) -> Option<Vec<u8>> {
        let e = self.find(name)?;
        if e.name.ends_with('/') {
            return None;
        }
        if u32le(&self.data, e.local)? != 0x0403_4B50 {
            return None;
        }
        let nl = u16le(&self.data, e.local + 26)? as usize;
        let xl = u16le(&self.data, e.local + 28)? as usize;
        let start = e.local + 30 + nl + xl;
        let raw = self.data.get(start..start + e.csize)?;
        match e.method {
            0 => Some(raw.to_vec()),
            8 => {
                let mut out = Vec::with_capacity(e.usize_);
                flate2::read::DeflateDecoder::new(raw).take(e.usize_ as u64 + 1).read_to_end(&mut out).ok()?;
                Some(out)
            }
            _ => None,
        }
    }
}

/// 시험·도구용: 저장(0) 방식 zip 쓰기 (이름, 내용)
pub fn write_stored(files: &[(&str, &[u8])]) -> Vec<u8> {
    fn crc32(b: &[u8]) -> u32 {
        let mut c = 0xFFFF_FFFFu32;
        for &x in b {
            c ^= x as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 };
            }
        }
        !c
    }
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, body) in files {
        let off = out.len() as u32;
        let crc = crc32(body);
        let n = name.as_bytes();
        out.extend_from_slice(&0x0403_4B50u32.to_le_bytes());
        out.extend_from_slice(&[20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&(body.len() as u32).to_le_bytes());
        out.extend_from_slice(&(body.len() as u32).to_le_bytes());
        out.extend_from_slice(&(n.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(n);
        out.extend_from_slice(body);
        central.extend_from_slice(&0x0201_4B50u32.to_le_bytes());
        central.extend_from_slice(&[20, 0, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&(body.len() as u32).to_le_bytes());
        central.extend_from_slice(&(body.len() as u32).to_le_bytes());
        central.extend_from_slice(&(n.len() as u16).to_le_bytes());
        central.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        central.extend_from_slice(&off.to_le_bytes());
        central.extend_from_slice(n);
    }
    let cd = out.len() as u32;
    out.extend_from_slice(&central);
    out.extend_from_slice(&0x0605_4B50u32.to_le_bytes());
    out.extend_from_slice(&[0, 0, 0, 0]);
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&(central.len() as u32).to_le_bytes());
    out.extend_from_slice(&cd.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}
