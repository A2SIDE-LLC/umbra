//! NBT 읽기/쓰기 (빅엔디언, 1.8 형식). 정품 dn(NBTTagCompound)·du(NBTTagList)·dx(CompressedStreamTools).
//! 컴파운드는 키 순서를 지키도록 Vec 로 둔다 (읽은 파일을 그대로 다시 쓰면 같은 순서).

use std::io::{self, Read, Write};

#[derive(Debug, Clone, PartialEq)]
pub enum Tag {
    End,
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    Bytes(Vec<u8>),
    Str(String),
    /// (원소 종류, 원소들) — 빈 목록도 종류를 보존한다
    List(u8, Vec<Tag>),
    Compound(Compound),
    Ints(Vec<i32>),
    /// ---- isflat ---- 12 long 배열 (1.13+ 청크 BlockStates·Heightmaps — 1.12 이전 세계에는 없다)
    Longs(Vec<i64>),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Compound(pub Vec<(String, Tag)>);

impl Compound {
    pub fn new() -> Self {
        Compound(Vec::new())
    }
    pub fn get(&self, k: &str) -> Option<&Tag> {
        self.0.iter().find(|(n, _)| n == k).map(|(_, t)| t)
    }
    pub fn get_mut(&mut self, k: &str) -> Option<&mut Tag> {
        self.0.iter_mut().find(|(n, _)| n == k).map(|(_, t)| t)
    }
    pub fn has(&self, k: &str) -> bool {
        self.get(k).is_some()
    }
    pub fn set(&mut self, k: &str, t: Tag) {
        if let Some(v) = self.get_mut(k) {
            *v = t;
        } else {
            self.0.push((k.to_string(), t));
        }
    }
    pub fn remove(&mut self, k: &str) -> Option<Tag> {
        let i = self.0.iter().position(|(n, _)| n == k)?;
        Some(self.0.remove(i).1)
    }
    pub fn int(&self, k: &str) -> i64 {
        self.get(k).and_then(Tag::int).unwrap_or(0)
    }
    pub fn float(&self, k: &str) -> f64 {
        self.get(k).and_then(Tag::float).unwrap_or(0.0)
    }
    pub fn boolean(&self, k: &str) -> bool {
        self.int(k) != 0
    }
    pub fn str(&self, k: &str) -> &str {
        self.get(k).and_then(Tag::str).unwrap_or("")
    }
    pub fn compound(&self, k: &str) -> Option<&Compound> {
        match self.get(k) {
            Some(Tag::Compound(c)) => Some(c),
            _ => None,
        }
    }
    pub fn compound_mut(&mut self, k: &str) -> Option<&mut Compound> {
        match self.get_mut(k) {
            Some(Tag::Compound(c)) => Some(c),
            _ => None,
        }
    }
    pub fn list(&self, k: &str) -> &[Tag] {
        match self.get(k) {
            Some(Tag::List(_, v)) => v,
            _ => &[],
        }
    }
    pub fn bytes(&self, k: &str) -> Option<&[u8]> {
        match self.get(k) {
            Some(Tag::Bytes(v)) => Some(v),
            _ => None,
        }
    }
    pub fn ints(&self, k: &str) -> Option<&[i32]> {
        match self.get(k) {
            Some(Tag::Ints(v)) => Some(v),
            _ => None,
        }
    }
    /// ---- isflat ---- long 배열
    pub fn longs(&self, k: &str) -> Option<&[i64]> {
        match self.get(k) {
            Some(Tag::Longs(v)) => Some(v),
            _ => None,
        }
    }
    /// dn.a(String, int) 처럼 종류가 맞을 때만 숫자 (없으면 None)
    pub fn opt_int(&self, k: &str) -> Option<i64> {
        self.get(k).and_then(Tag::int)
    }
}

impl Tag {
    pub fn id(&self) -> u8 {
        match self {
            Tag::End => 0,
            Tag::Byte(_) => 1,
            Tag::Short(_) => 2,
            Tag::Int(_) => 3,
            Tag::Long(_) => 4,
            Tag::Float(_) => 5,
            Tag::Double(_) => 6,
            Tag::Bytes(_) => 7,
            Tag::Str(_) => 8,
            Tag::List(..) => 9,
            Tag::Compound(_) => 10,
            Tag::Ints(_) => 11,
            Tag::Longs(_) => 12,
        }
    }
    pub fn int(&self) -> Option<i64> {
        Some(match self {
            Tag::Byte(v) => *v as i64,
            Tag::Short(v) => *v as i64,
            Tag::Int(v) => *v as i64,
            Tag::Long(v) => *v,
            Tag::Float(v) => *v as i64,
            Tag::Double(v) => *v as i64,
            _ => return None,
        })
    }
    pub fn float(&self) -> Option<f64> {
        Some(match self {
            Tag::Float(v) => *v as f64,
            Tag::Double(v) => *v,
            t => t.int()? as f64,
        })
    }
    pub fn str(&self) -> Option<&str> {
        match self {
            Tag::Str(v) => Some(v),
            _ => None,
        }
    }
    pub fn compound(&self) -> Option<&Compound> {
        match self {
            Tag::Compound(c) => Some(c),
            _ => None,
        }
    }
    pub fn list(&self) -> &[Tag] {
        match self {
            Tag::List(_, v) => v,
            _ => &[],
        }
    }
    pub fn list_of(items: Vec<Tag>) -> Tag {
        let id = items.first().map(Tag::id).unwrap_or(0);
        Tag::List(id, items)
    }
    pub fn doubles(v: &[f64]) -> Tag {
        Tag::List(6, v.iter().map(|d| Tag::Double(*d)).collect())
    }
    pub fn floats(v: &[f32]) -> Tag {
        Tag::List(5, v.iter().map(|d| Tag::Float(*d)).collect())
    }
}

struct Rd<'a> {
    b: &'a [u8],
    p: usize,
    /// **isrvsec** 정품 dw NBTSizeTracker: 태그마다 「비트 / 8」 을 더해 상한을 넘으면 실패. None = dw.a (상한 없음 — 파일 읽기)
    limit: Option<u64>,
    used: u64,
}

/// 정품 em.h() readNBTTagCompoundFromBuffer: `new dw(2097152L)`
pub const NET_NBT_LIMIT: u64 = 2097152;

fn bad(m: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("NBT: {m}"))
}

impl<'a> Rd<'a> {
    /// dw.a(long): `c += v / 8; if (c > b) throw "Tried to read NBT tag that was too big"`
    fn charge(&mut self, bits: u64) -> io::Result<()> {
        if let Some(l) = self.limit {
            self.used += bits / 8;
            if self.used > l {
                return Err(bad("Tried to read NBT tag that was too big"));
            }
        }
        Ok(())
    }
    fn take(&mut self, n: usize) -> io::Result<&'a [u8]> {
        if self.p + n > self.b.len() {
            return Err(bad("짧음"));
        }
        let s = &self.b[self.p..self.p + n];
        self.p += n;
        Ok(s)
    }
    fn u8(&mut self) -> io::Result<u8> {
        Ok(self.take(1)?[0])
    }
    fn i16(&mut self) -> io::Result<i16> {
        Ok(i16::from_be_bytes(self.take(2)?.try_into().unwrap()))
    }
    fn i32(&mut self) -> io::Result<i32> {
        Ok(i32::from_be_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn i64(&mut self) -> io::Result<i64> {
        Ok(i64::from_be_bytes(self.take(8)?.try_into().unwrap()))
    }
    fn len(&mut self) -> io::Result<usize> {
        let n = self.i32()?;
        if n < 0 || n as usize > self.b.len() * 8 + 64 {
            return Err(bad("길이"));
        }
        Ok(n as usize)
    }
    /// java DataInput.readUTF (수정 UTF-8). 보통 문자열은 표준 UTF-8 과 같다.
    fn string(&mut self) -> io::Result<String> {
        let n = self.i16()? as u16 as usize;
        let raw = self.take(n)?;
        Ok(match std::str::from_utf8(raw) {
            Ok(s) => s.to_string(),
            Err(_) => decode_mutf8(raw),
        })
    }
    fn payload(&mut self, id: u8, depth: u32) -> io::Result<Tag> {
        if depth > 512 {
            return Err(bad("너무 깊음"));
        }
        // 태그 종류별 dw 몫 (정품 dm 72 · dz 80 · dt 96 · dv 128 · dr 96 · dp 128 · dl 192+8n · ea 288+16·길이 · du 296+32n · dn 384 · ds 192+32n · dq 64)
        Ok(match id {
            1 => {
                self.charge(72)?;
                Tag::Byte(self.u8()? as i8)
            }
            2 => {
                self.charge(80)?;
                Tag::Short(self.i16()?)
            }
            3 => {
                self.charge(96)?;
                Tag::Int(self.i32()?)
            }
            4 => {
                self.charge(128)?;
                Tag::Long(self.i64()?)
            }
            5 => {
                self.charge(96)?;
                Tag::Float(f32::from_bits(self.i32()? as u32))
            }
            6 => {
                self.charge(128)?;
                Tag::Double(f64::from_bits(self.i64()? as u64))
            }
            7 => {
                self.charge(192)?;
                let n = self.len()?;
                self.charge(8 * n as u64)?;
                Tag::Bytes(self.take(n)?.to_vec())
            }
            8 => {
                self.charge(288)?;
                let s = self.string()?;
                self.charge(16 * s.encode_utf16().count() as u64)?;
                Tag::Str(s)
            }
            9 => {
                self.charge(296)?;
                let el = self.u8()?;
                let n = self.i32()?.max(0) as usize;
                if n > self.b.len() {
                    return Err(bad("목록 길이"));
                }
                // du.a: `if (d == 0 && n > 0) throw "Missing type on ListTag"` — 0바이트짜리 End 를 수백만 개 만드는 폭탄 (isrvsec)
                if self.limit.is_some() && el == 0 && n > 0 {
                    return Err(bad("Missing type on ListTag"));
                }
                self.charge(32 * n as u64)?;
                let mut v = Vec::with_capacity(n.min(4096));
                for _ in 0..n {
                    v.push(self.payload(el, depth + 1)?);
                }
                Tag::List(el, v)
            }
            10 => {
                self.charge(384)?;
                let mut c = Compound::new();
                loop {
                    let t = self.u8()?;
                    if t == 0 {
                        break;
                    }
                    let name = self.string()?;
                    self.charge(224 + 16 * name.encode_utf16().count() as u64)?;
                    let v = self.payload(t, depth + 1)?;
                    // dn.a: 같은 이름이 또 오면 덮어쓰고 288 을 더 센다 (HashMap.put)
                    if self.limit.is_some() && c.0.iter().any(|(k, _)| *k == name) {
                        self.charge(288)?;
                        c.0.retain(|(k, _)| *k != name);
                    }
                    c.0.push((name, v));
                }
                Tag::Compound(c)
            }
            11 => {
                self.charge(192)?;
                let n = self.len()?;
                self.charge(32 * n as u64)?;
                let raw = self.take(n * 4)?;
                Tag::Ints(raw.chunks(4).map(|b| i32::from_be_bytes(b.try_into().unwrap())).collect())
            }
            // ---- isflat ---- 1.12 정품 dw 표에 12 가 없어 예전엔 「모르는 종류」 — 1.16 세계(BlockStates)를 읽으려고 더함
            12 => {
                self.charge(192)?;
                let n = self.len()?;
                self.charge(64 * n as u64)?;
                let raw = self.take(n * 8)?;
                Tag::Longs(raw.chunks(8).map(|b| i64::from_be_bytes(b.try_into().unwrap())).collect())
            }
            0 => {
                self.charge(64)?;
                Tag::End
            }
            _ => return Err(bad("모르는 종류")),
        })
    }
}

fn decode_mutf8(raw: &[u8]) -> String {
    let mut out = Vec::<u16>::new();
    let mut i = 0;
    while i < raw.len() {
        let a = raw[i] as u16;
        if a & 0x80 == 0 {
            out.push(a);
            i += 1;
        } else if a & 0xE0 == 0xC0 && i + 1 < raw.len() {
            out.push(((a & 0x1F) << 6) | (raw[i + 1] as u16 & 0x3F));
            i += 2;
        } else if i + 2 < raw.len() {
            out.push(((a & 0x0F) << 12) | ((raw[i + 1] as u16 & 0x3F) << 6) | (raw[i + 2] as u16 & 0x3F));
            i += 3;
        } else {
            break;
        }
    }
    String::from_utf16_lossy(&out)
}

/// 이름 붙은 루트 하나 (dx.a(DataInput)). 루트 이름은 버린다.
pub fn read(b: &[u8]) -> io::Result<Compound> {
    let mut r = Rd { b, p: 0, limit: None, used: 0 };
    let id = r.u8()?;
    if id != 10 {
        return Err(bad("루트가 컴파운드가 아님"));
    }
    let _ = r.string()?;
    match r.payload(10, 0)? {
        Tag::Compound(c) => Ok(c),
        _ => unreachable!(),
    }
}

/// 이름 없는 태그 하나 (패킷의 슬롯 NBT: 종류 바이트 + 빈 이름 + 본문). 0 이면 None
pub fn read_net(b: &[u8]) -> io::Result<(Option<Compound>, usize)> {
    let mut r = Rd { b, p: 0, limit: Some(NET_NBT_LIMIT), used: 0 };
    let id = r.u8()?;
    if id == 0 {
        return Ok((None, 1));
    }
    if id != 10 {
        return Err(bad("슬롯 NBT 가 컴파운드가 아님"));
    }
    let _ = r.string()?;
    match r.payload(10, 0)? {
        Tag::Compound(c) => Ok((Some(c), r.p)),
        _ => unreachable!(),
    }
}

fn put_string(o: &mut Vec<u8>, s: &str) {
    // java writeUTF: 0 은 C0 80, 보조 평면은 서로게이트 두 개(각 3바이트)
    let mut enc = Vec::with_capacity(s.len());
    for u in s.encode_utf16() {
        match u {
            1..=0x7F => enc.push(u as u8),
            0 | 0x80..=0x7FF => {
                enc.push(0xC0 | (u >> 6) as u8);
                enc.push(0x80 | (u & 0x3F) as u8);
            }
            _ => {
                enc.push(0xE0 | (u >> 12) as u8);
                enc.push(0x80 | ((u >> 6) & 0x3F) as u8);
                enc.push(0x80 | (u & 0x3F) as u8);
            }
        }
    }
    let n = enc.len().min(65535);
    o.extend_from_slice(&(n as u16).to_be_bytes());
    o.extend_from_slice(&enc[..n]);
}

fn put_payload(o: &mut Vec<u8>, t: &Tag) {
    match t {
        Tag::End => {}
        Tag::Byte(v) => o.push(*v as u8),
        Tag::Short(v) => o.extend_from_slice(&v.to_be_bytes()),
        Tag::Int(v) => o.extend_from_slice(&v.to_be_bytes()),
        Tag::Long(v) => o.extend_from_slice(&v.to_be_bytes()),
        Tag::Float(v) => o.extend_from_slice(&v.to_bits().to_be_bytes()),
        Tag::Double(v) => o.extend_from_slice(&v.to_bits().to_be_bytes()),
        Tag::Bytes(v) => {
            o.extend_from_slice(&(v.len() as i32).to_be_bytes());
            o.extend_from_slice(v);
        }
        Tag::Str(s) => put_string(o, s),
        Tag::List(el, v) => {
            let el = v.first().map(Tag::id).unwrap_or(*el);
            o.push(el);
            o.extend_from_slice(&(v.len() as i32).to_be_bytes());
            for x in v {
                put_payload(o, x);
            }
        }
        Tag::Compound(c) => put_compound(o, c),
        Tag::Ints(v) => {
            o.extend_from_slice(&(v.len() as i32).to_be_bytes());
            for x in v {
                o.extend_from_slice(&x.to_be_bytes());
            }
        }
        Tag::Longs(v) => {
            o.extend_from_slice(&(v.len() as i32).to_be_bytes());
            for x in v {
                o.extend_from_slice(&x.to_be_bytes());
            }
        }
    }
}

fn put_compound(o: &mut Vec<u8>, c: &Compound) {
    for (k, v) in &c.0 {
        o.push(v.id());
        put_string(o, k);
        put_payload(o, v);
    }
    o.push(0);
}

/// 이름 "" 인 루트 (dx.a(dn, DataOutput))
pub fn write(c: &Compound) -> Vec<u8> {
    let mut o = Vec::new();
    o.push(10);
    put_string(&mut o, "");
    put_compound(&mut o, c);
    o
}

/// gzip 파일 (level.dat, playerdata) 읽기 — dx.a(InputStream)
pub fn read_gzip(bytes: &[u8]) -> io::Result<Compound> {
    let mut raw = Vec::new();
    flate2::read::GzDecoder::new(bytes).read_to_end(&mut raw)?;
    read(&raw)
}

pub fn write_gzip(c: &Compound) -> io::Result<Vec<u8>> {
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    gz.write_all(&write(c))?;
    gz.finish()
}

/// 원자적으로 파일 쓰기 (임시 파일 → rename). 정품 level.dat 는 _new → _old 순서로 바꿔 끼운다 (atp.a)
pub fn save_gzip_file(path: &std::path::Path, c: &Compound) -> io::Result<()> {
    let data = write_gzip(c)?;
    let tmp = path.with_extension("dat_new");
    std::fs::write(&tmp, data)?;
    if path.exists() {
        let old = path.with_extension("dat_old");
        let _ = std::fs::remove_file(&old);
        let _ = std::fs::rename(path, &old);
    }
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roundtrip_keeps_order_and_types() {
        let mut c = Compound::new();
        c.set("b", Tag::Byte(-3));
        c.set("a", Tag::Str("세계 é".into()));
        c.set("l", Tag::List(10, vec![]));
        c.set("i", Tag::Ints(vec![1, -2, 3]));
        c.set("d", Tag::doubles(&[1.5, -2.0]));
        let mut inner = Compound::new();
        inner.set("x", Tag::Long(1 << 40));
        c.set("c", Tag::Compound(inner));
        let back = read(&write(&c)).unwrap();
        assert_eq!(back, c);
        let gz = read_gzip(&write_gzip(&c).unwrap()).unwrap();
        assert_eq!(gz, c);
    }
}
