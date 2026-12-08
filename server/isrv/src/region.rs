//! Anvil 지역 파일 (r.X.Z.mca). 정품 RegionFile(aqo)·RegionFileCache(aqp).
//! 머리 8KiB = 위치표(섹터번호<<8 | 섹터수) 1024개 + 시각표 1024개. 청크 = 길이(i32, 압축종류 바이트 포함) + 종류(1 gzip, 2 zlib) + 본문.

use crate::nbt::{self, Compound};
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

const SECTOR: usize = 4096;

pub struct RegionFile {
    file: File,
    offsets: [u32; 1024],
    stamps: [u32; 1024],
    /// 섹터 사용 표 (정품 f: ArrayList<Boolean>)
    free: Vec<bool>,
}

impl RegionFile {
    pub fn open(path: &Path) -> io::Result<RegionFile> {
        let mut file = OpenOptions::new().read(true).write(true).create(true).truncate(false).open(path)?;
        let mut len = file.metadata()?.len() as usize;
        // aqo.<init>: 8KiB 미만이면 머리를 0 으로 채우고, 4KiB 배수가 아니면 뒤를 0 으로 채운다
        if len < SECTOR * 2 {
            file.seek(SeekFrom::Start(0))?;
            file.write_all(&vec![0u8; SECTOR * 2])?;
            len = SECTOR * 2;
        }
        if len % SECTOR != 0 {
            let pad = SECTOR - len % SECTOR;
            file.seek(SeekFrom::End(0))?;
            file.write_all(&vec![0u8; pad])?;
            len += pad;
        }
        let mut head = vec![0u8; SECTOR * 2];
        file.seek(SeekFrom::Start(0))?;
        file.read_exact(&mut head)?;
        let mut offsets = [0u32; 1024];
        let mut stamps = [0u32; 1024];
        for i in 0..1024 {
            offsets[i] = u32::from_be_bytes(head[i * 4..i * 4 + 4].try_into().unwrap());
            stamps[i] = u32::from_be_bytes(head[SECTOR + i * 4..SECTOR + i * 4 + 4].try_into().unwrap());
        }
        let sectors = len / SECTOR;
        let mut free = vec![true; sectors];
        free[0] = false;
        free[1] = false;
        for &o in &offsets {
            let (start, n) = ((o >> 8) as usize, (o & 0xFF) as usize);
            if o != 0 && start + n <= sectors {
                for s in start..start + n {
                    free[s] = false;
                }
            }
        }
        Ok(RegionFile { file, offsets, stamps, free })
    }

    pub fn has(&self, lx: i32, lz: i32) -> bool {
        self.offsets[(lx + lz * 32) as usize] != 0
    }

    /// aqo.a(int,int) → 압축 풀린 NBT 루트
    pub fn read(&mut self, lx: i32, lz: i32) -> io::Result<Option<Compound>> {
        let o = self.offsets[(lx + lz * 32) as usize];
        if o == 0 {
            return Ok(None);
        }
        let (start, n) = ((o >> 8) as usize, (o & 0xFF) as usize);
        if start + n > self.free.len() {
            return Ok(None);
        }
        self.file.seek(SeekFrom::Start((start * SECTOR) as u64))?;
        let mut lenb = [0u8; 5];
        self.file.read_exact(&mut lenb)?;
        let len = i32::from_be_bytes(lenb[..4].try_into().unwrap());
        if len <= 1 || len as usize > n * SECTOR {
            return Ok(None);
        }
        let mut data = vec![0u8; len as usize - 1];
        self.file.read_exact(&mut data)?;
        let mut raw = Vec::new();
        match lenb[4] {
            1 => {
                flate2::read::GzDecoder::new(&data[..]).read_to_end(&mut raw)?;
            }
            2 => {
                flate2::read::ZlibDecoder::new(&data[..]).read_to_end(&mut raw)?;
            }
            _ => return Ok(None),
        }
        nbt::read(&raw).map(Some)
    }

    /// 청크 NBT → zlib (aqo.a 의 압축 부분). 작업 스레드가 해도 되는 순수 계산
    pub fn compress(c: &Compound) -> io::Result<Vec<u8>> {
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        z.write_all(&nbt::write(c))?;
        z.finish()
    }

    /// aqo.a(int,int,byte[],int): zlib 로 압축해 같은 자리에 들어가면 그 자리, 아니면 빈 섹터 줄 또는 파일 끝
    pub fn write(&mut self, lx: i32, lz: i32, c: &Compound, stamp: u32) -> io::Result<()> {
        let data = RegionFile::compress(c)?;
        self.write_z(lx, lz, &data, stamp)
    }

    /// 이미 압축한 청크 본문을 쓴다 (압축은 작업 스레드가 — docs/lanes/rs-mt.md)
    pub fn write_z(&mut self, lx: i32, lz: i32, data: &[u8], stamp: u32) -> io::Result<()> {
        let need = (data.len() + 5).div_ceil(SECTOR);
        if need >= 256 {
            return Err(io::Error::other("청크가 1MiB 를 넘음"));
        }
        let idx = (lx + lz * 32) as usize;
        let o = self.offsets[idx];
        let (old_start, old_n) = ((o >> 8) as usize, (o & 0xFF) as usize);
        let start = if o != 0 && old_n == need {
            old_start
        } else {
            for s in old_start..(old_start + old_n).min(self.free.len()) {
                if o != 0 {
                    self.free[s] = true;
                }
            }
            // 처음 맞는 빈 줄
            let mut run = 0;
            let mut found = None;
            for (i, &f) in self.free.iter().enumerate() {
                if f {
                    run += 1;
                    if run == need {
                        found = Some(i + 1 - need);
                        break;
                    }
                } else {
                    run = 0;
                }
            }
            match found {
                Some(s) => s,
                None => {
                    let s = self.free.len();
                    self.free.resize(s + need, true);
                    s
                }
            }
        };
        for s in start..start + need {
            self.free[s] = false;
        }
        let mut buf = Vec::with_capacity(need * SECTOR);
        buf.extend_from_slice(&((data.len() + 1) as i32).to_be_bytes());
        buf.push(2);
        buf.extend_from_slice(data);
        buf.resize(need * SECTOR, 0);
        self.file.seek(SeekFrom::Start((start * SECTOR) as u64))?;
        self.file.write_all(&buf)?;
        self.offsets[idx] = ((start as u32) << 8) | need as u32;
        self.stamps[idx] = stamp;
        self.file.seek(SeekFrom::Start((idx * 4) as u64))?;
        self.file.write_all(&self.offsets[idx].to_be_bytes())?;
        self.file.seek(SeekFrom::Start((SECTOR + idx * 4) as u64))?;
        self.file.write_all(&self.stamps[idx].to_be_bytes())?;
        Ok(())
    }

    /// 정품 aqo 도 fsync 하지 않는다 (RandomAccessFile 쓰기 그대로)
    pub fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

/// 차원 폴더 하나의 region/ 파일들 (aqp)
pub struct Regions {
    dir: PathBuf,
    open: HashMap<(i32, i32), RegionFile>,
}

impl Regions {
    pub fn new(dim_dir: &Path) -> Regions {
        Regions { dir: dim_dir.join("region"), open: HashMap::new() }
    }

    fn get(&mut self, cx: i32, cz: i32, create: bool) -> io::Result<Option<&mut RegionFile>> {
        let key = (cx >> 5, cz >> 5);
        if !self.open.contains_key(&key) {
            let path = self.dir.join(format!("r.{}.{}.mca", key.0, key.1));
            if !path.exists() && !create {
                return Ok(None);
            }
            std::fs::create_dir_all(&self.dir)?;
            // 정품 aqp 는 256 개 넘으면 다 닫는다
            if self.open.len() >= 256 {
                self.open.clear();
            }
            self.open.insert(key, RegionFile::open(&path)?);
        }
        Ok(self.open.get_mut(&key))
    }

    /// 지역 파일에 이 청크가 있나 (정품 `aqo.a(int,int)` 의 존재 검사 — 파일이 없으면 false)
    pub fn has(&mut self, cx: i32, cz: i32) -> bool {
        matches!(self.get(cx, cz, false), Ok(Some(r)) if r.has(cx & 31, cz & 31))
    }

    pub fn read(&mut self, cx: i32, cz: i32) -> io::Result<Option<Compound>> {
        match self.get(cx, cz, false)? {
            Some(r) => r.read(cx & 31, cz & 31),
            None => Ok(None),
        }
    }

    pub fn write(&mut self, cx: i32, cz: i32, c: &Compound) -> io::Result<()> {
        let data = RegionFile::compress(c)?;
        self.write_z(cx, cz, &data)
    }

    /// 이미 압축한 본문을 쓴다 (docs/lanes/rs-mt.md — 압축은 작업 스레드)
    pub fn write_z(&mut self, cx: i32, cz: i32, data: &[u8]) -> io::Result<()> {
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as u32).unwrap_or(0);
        let r = self.get(cx, cz, true)?.expect("만듦");
        r.write_z(cx & 31, cz & 31, data, stamp)
    }

    pub fn flush(&mut self) -> io::Result<()> {
        for r in self.open.values_mut() {
            r.flush()?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nbt::Tag;
    #[test]
    fn write_read_grow() {
        let dir = crate::scratch().join(format!("isrv-region-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut r = Regions::new(&dir);
        let mut c = Compound::new();
        c.set("x", Tag::Int(5));
        r.write(-1, 33, &c).unwrap();
        // 커져서 자리 옮김
        c.set("big", Tag::Bytes((0..20000u32).map(|i| (i.wrapping_mul(2654435761) >> 13) as u8).collect()));
        r.write(-1, 33, &c).unwrap();
        r.write(0, 0, &c).unwrap();
        drop(r);
        let mut r = Regions::new(&dir);
        assert_eq!(r.read(-1, 33).unwrap().unwrap(), c);
        assert_eq!(r.read(0, 0).unwrap().unwrap(), c);
        assert!(r.read(1, 1).unwrap().is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
