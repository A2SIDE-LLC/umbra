//! 1.8.9 프로토콜(47) 바이트 다루기: VarInt·문자열·위치·슬롯, 길이 프레임과 zlib 압축 (정품 em/ej/ei/eh 파이프라인).

use crate::nbt::{self, Compound};
use std::io::{self, Read, Write};

pub const PROTOCOL: i32 = 47;
/// 정품 server.properties network-compression-threshold 기본값
pub const COMPRESSION: i32 = 256;

fn bad(m: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, m.to_string())
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: i16,
    pub count: i8,
    pub damage: i16,
    pub tag: Option<Compound>,
}

impl Item {
    pub fn new(id: i16, count: i8, damage: i16) -> Item {
        Item { id, count, damage, tag: None }
    }
    pub fn max_stack(&self) -> i32 {
        crate::block::item(self.id as i32).map(|r| r.stack).unwrap_or(64)
    }
    /// zx.a(zx) + zx.a(zx, zx): 같은 종류·손상값·태그면 쌓인다
    pub fn stacks_with(&self, o: &Item) -> bool {
        self.id == o.id && self.damage == o.damage && self.tag == o.tag
    }
    /// zx.b(dn) writeToNBT
    pub fn to_nbt(&self, slot: Option<i8>) -> Compound {
        let mut c = Compound::new();
        if let Some(s) = slot {
            c.set("Slot", nbt::Tag::Byte(s));
        }
        // v5 블록 아이템은 이름에 이미 `모드id:` 가 있다
        let name = crate::block::item(self.id as i32).map(|r| if r.name.contains(':') { r.name.to_string() } else { format!("minecraft:{}", r.name) }).unwrap_or_else(|| self.id.to_string());
        c.set("id", nbt::Tag::Str(name));
        c.set("Count", nbt::Tag::Byte(self.count));
        c.set("Damage", nbt::Tag::Short(self.damage));
        if let Some(t) = &self.tag {
            c.set("tag", nbt::Tag::Compound(t.clone()));
        }
        c
    }
    /// zx.c(dn) readFromNBT: id 는 문자열(1.8) 또는 숫자(옛 저장)
    ///
    /// ---- itemalias ---- 세계·플레이어 데이터를 읽는 길은 모두 여기를 지난다 (상자·화로·호퍼·모드 컨테이너 타일, 떨어진 아이템,
    /// 액자, 갑옷 거치대, 플레이어 인벤토리·엔더상자, 몹 장비, 수레 …). 모드가 `mc_reg.item_alias` 로 낸 옛 이름이면
    /// 새 번호로 바꾸고 damage 를 덮는다 — 옛 이름이 아직 등록돼 있어도 별칭이 이긴다. `tag` 는 그대로
    pub fn from_nbt(c: &Compound) -> Option<Item> {
        let tid = c.get("id")?;
        let alias = match tid {
            nbt::Tag::Str(s) => crate::v5::item::alias(Some(s), 0),
            t => t.int().and_then(|n| crate::v5::item::alias(None, n as i16)),
        };
        let id = match (alias, tid) {
            (Some((n, _)), _) => n,
            (None, nbt::Tag::Str(s)) => match crate::block::item_by_name(s) {
                Some(r) => r.id as i16,
                None => s.parse().ok()?,
            },
            (None, t) => t.int()? as i16,
        };
        // 정품 zx.a(dn): 아이템 종류(b() != null)만 본다 — Count 가 0 이하여도 스택이다
        // (원커맨드의 Equipment:[{id:..}] 처럼 Count 를 안 쓰면 0개짜리로 거치대 머리에 그대로 그려진다)
        let count = c.int("Count") as i8;
        if id <= 0 {
            return None;
        }
        let mut damage = (c.int("Damage") as i16).max(0);
        if let Some(a) = alias {
            damage = crate::v5::item::apply_alias(a, damage).1;
        }
        Some(Item { id, count, damage, tag: c.compound("tag").cloned() })
    }
}

pub struct Buf<'a> {
    b: &'a [u8],
    pub p: usize,
}

impl<'a> Buf<'a> {
    pub fn new(b: &'a [u8]) -> Self {
        Buf { b, p: 0 }
    }
    pub fn left(&self) -> usize {
        self.b.len() - self.p
    }
    pub fn take(&mut self, n: usize) -> io::Result<&'a [u8]> {
        if self.p + n > self.b.len() {
            return Err(bad("패킷 짧음"));
        }
        let s = &self.b[self.p..self.p + n];
        self.p += n;
        Ok(s)
    }
    /// 남은 바이트 (읽은 자리는 그대로)
    pub fn rest_peek(&self) -> &'a [u8] {
        &self.b[self.p..]
    }
    pub fn rest(&mut self) -> &'a [u8] {
        let s = &self.b[self.p..];
        self.p = self.b.len();
        s
    }
    pub fn u8(&mut self) -> io::Result<u8> {
        Ok(self.take(1)?[0])
    }
    pub fn i8(&mut self) -> io::Result<i8> {
        Ok(self.u8()? as i8)
    }
    pub fn bool(&mut self) -> io::Result<bool> {
        Ok(self.u8()? != 0)
    }
    pub fn i16(&mut self) -> io::Result<i16> {
        Ok(i16::from_be_bytes(self.take(2)?.try_into().unwrap()))
    }
    pub fn u16(&mut self) -> io::Result<u16> {
        Ok(u16::from_be_bytes(self.take(2)?.try_into().unwrap()))
    }
    pub fn i32(&mut self) -> io::Result<i32> {
        Ok(i32::from_be_bytes(self.take(4)?.try_into().unwrap()))
    }
    pub fn i64(&mut self) -> io::Result<i64> {
        Ok(i64::from_be_bytes(self.take(8)?.try_into().unwrap()))
    }
    pub fn f32(&mut self) -> io::Result<f32> {
        Ok(f32::from_bits(self.i32()? as u32))
    }
    pub fn f64(&mut self) -> io::Result<f64> {
        Ok(f64::from_bits(self.i64()? as u64))
    }
    pub fn varint(&mut self) -> io::Result<i32> {
        let mut v: u32 = 0;
        for i in 0..5 {
            let b = self.u8()?;
            v |= ((b & 0x7F) as u32) << (7 * i);
            if b & 0x80 == 0 {
                return Ok(v as i32);
            }
        }
        Err(bad("VarInt 너무 김"))
    }
    pub fn string(&mut self, max: usize) -> io::Result<String> {
        let n = self.varint()?;
        if n < 0 || n as usize > max * 4 {
            return Err(bad("문자열 길이"));
        }
        let s = String::from_utf8(self.take(n as usize)?.to_vec()).map_err(|_| bad("UTF-8"))?;
        if s.chars().count() > max {
            return Err(bad("문자열이 너무 김"));
        }
        Ok(s)
    }
    /// cj.a(long): x 26비트 · y 12비트 · z 26비트
    pub fn pos(&mut self) -> io::Result<(i32, i32, i32)> {
        let v = self.i64()?;
        Ok(((v >> 38) as i32, ((v << 26) >> 52) as i32, ((v << 38) >> 38) as i32))
    }
    /// em.i() readItemStackFromBuffer
    pub fn slot(&mut self) -> io::Result<Option<Item>> {
        let id = self.i16()?;
        if id < 0 {
            return Ok(None);
        }
        let count = self.i8()?;
        let damage = self.i16()?;
        let (tag, used) = nbt::read_net(&self.b[self.p..])?;
        self.p += used;
        Ok(Some(Item { id, count, damage, tag }))
    }
}

#[derive(Default)]
pub struct Out(pub Vec<u8>);

impl Out {
    pub fn id(id: i32) -> Out {
        let mut o = Out(Vec::with_capacity(32));
        o.varint(id);
        o
    }
    pub fn u8(&mut self, v: u8) -> &mut Self {
        self.0.push(v);
        self
    }
    pub fn i8(&mut self, v: i8) -> &mut Self {
        self.0.push(v as u8);
        self
    }
    pub fn bool(&mut self, v: bool) -> &mut Self {
        self.0.push(v as u8);
        self
    }
    pub fn i16(&mut self, v: i16) -> &mut Self {
        self.0.extend_from_slice(&v.to_be_bytes());
        self
    }
    pub fn u16(&mut self, v: u16) -> &mut Self {
        self.0.extend_from_slice(&v.to_be_bytes());
        self
    }
    pub fn i32(&mut self, v: i32) -> &mut Self {
        self.0.extend_from_slice(&v.to_be_bytes());
        self
    }
    pub fn i64(&mut self, v: i64) -> &mut Self {
        self.0.extend_from_slice(&v.to_be_bytes());
        self
    }
    pub fn f32(&mut self, v: f32) -> &mut Self {
        self.0.extend_from_slice(&v.to_bits().to_be_bytes());
        self
    }
    pub fn f64(&mut self, v: f64) -> &mut Self {
        self.0.extend_from_slice(&v.to_bits().to_be_bytes());
        self
    }
    pub fn varint(&mut self, v: i32) -> &mut Self {
        put_varint(&mut self.0, v);
        self
    }
    /// em.b(long) writeVarLong
    pub fn varlong(&mut self, v: i64) -> &mut Self {
        let mut u = v as u64;
        while u & !0x7f != 0 {
            self.0.push((u & 0x7f) as u8 | 0x80);
            u >>= 7;
        }
        self.0.push(u as u8);
        self
    }
    pub fn string(&mut self, s: &str) -> &mut Self {
        put_varint(&mut self.0, s.len() as i32);
        self.0.extend_from_slice(s.as_bytes());
        self
    }
    pub fn bytes(&mut self, b: &[u8]) -> &mut Self {
        self.0.extend_from_slice(b);
        self
    }
    pub fn pos(&mut self, x: i32, y: i32, z: i32) -> &mut Self {
        let v = ((x as i64 & 0x3FFFFFF) << 38) | ((y as i64 & 0xFFF) << 26) | (z as i64 & 0x3FFFFFF);
        self.i64(v)
    }
    pub fn uuid(&mut self, u: u128) -> &mut Self {
        self.0.extend_from_slice(&u.to_be_bytes());
        self
    }
    pub fn slot(&mut self, it: Option<&Item>) -> &mut Self {
        match it {
            None => self.i16(-1),
            Some(it) => {
                self.i16(it.id).i8(it.count).i16(it.damage);
                match &it.tag {
                    None => self.u8(0),
                    Some(t) => {
                        let mut raw = nbt::write(t);
                        // 이름 없는 루트: 종류 10 + 빈 이름("" 길이 0) — nbt::write 가 이미 그렇게 쓴다
                        self.0.append(&mut raw);
                        self
                    }
                }
            }
        }
    }
}

pub fn put_varint(o: &mut Vec<u8>, v: i32) {
    let mut u = v as u32;
    loop {
        if u & !0x7F == 0 {
            o.push(u as u8);
            return;
        }
        o.push((u as u8 & 0x7F) | 0x80);
        u >>= 7;
    }
}

pub fn read_varint<R: Read>(r: &mut R) -> io::Result<i32> {
    let mut v: u32 = 0;
    for i in 0..5 {
        let mut b = [0u8];
        r.read_exact(&mut b)?;
        v |= ((b[0] & 0x7F) as u32) << (7 * i);
        if b[0] & 0x80 == 0 {
            return Ok(v as i32);
        }
    }
    Err(bad("VarInt 너무 김"))
}

/// 패킷 하나 (id 포함 본문). threshold < 0 이면 압축 없음 (ei PacketDecompressor 앞뒤)
pub fn read_packet<R: Read>(r: &mut R, threshold: i32) -> io::Result<Vec<u8>> {
    read_packet_max(r, threshold, MAX_FRAME)
}

/// 길이 프레임 상한 — 정품 ef PacketSplitter 는 길이 VarInt 를 3바이트(21비트 = 2097151)까지만 읽는다
pub const MAX_FRAME: i32 = 2 * 1024 * 1024;
/// 압축 풀린 본문 상한 — 정품 ei "larger than protocol maximum of 2097152"
pub const MAX_INFLATED: i32 = 2097152;

/// `read_packet` 에 프레임 상한을 따로 준다 (로그인 전 단계는 작은 상한 — conn.rs).
/// **isrvsec**: 길이만큼 미리 잡지 않고 실제로 온 만큼만 늘린다 (길이만 보내고 멈추는 연결 수백 개가 2 MiB 씩 잡지 못하게),
/// 압축 풀기는 선언 길이(dlen)까지만 — 정품 ei 는 `new byte[dlen]` 에 inflate 하므로 그 이상은 애초에 안 만든다 (압축 폭탄)
pub fn read_packet_max<R: Read>(r: &mut R, threshold: i32, max_frame: i32) -> io::Result<Vec<u8>> {
    let len = read_varint(r)?;
    if !(0..=max_frame).contains(&len) {
        return Err(bad("패킷 길이"));
    }
    let mut raw = Vec::with_capacity((len as usize).min(64 * 1024));
    Read::take(&mut *r, len as u64).read_to_end(&mut raw)?;
    if raw.len() != len as usize {
        return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "패킷 중간에 끊김"));
    }
    if threshold < 0 {
        return Ok(raw);
    }
    let mut b = Buf::new(&raw);
    let dlen = b.varint()?;
    let rest = b.rest();
    if dlen == 0 {
        return Ok(rest.to_vec());
    }
    if dlen < threshold || dlen > MAX_INFLATED {
        return Err(bad("압축 길이"));
    }
    let mut out = Vec::with_capacity((dlen as usize).min(256 * 1024));
    // dlen + 1 까지만 푼다: 더 나오면 아래 길이 불일치로 끊는다 (끝없이 풀지 않는다)
    flate2::read::ZlibDecoder::new(rest).take(dlen as u64 + 1).read_to_end(&mut out)?;
    if out.len() != dlen as usize {
        return Err(bad("압축 길이 불일치"));
    }
    Ok(out)
}

/// 본문 → 길이 접두 프레임 (eh PacketCompressor + ej PacketPrepender)
pub fn frame(body: &[u8], threshold: i32) -> Vec<u8> {
    let mut out = Vec::with_capacity(body.len() + 8);
    if threshold < 0 {
        put_varint(&mut out, body.len() as i32);
        out.extend_from_slice(body);
    } else if (body.len() as i32) < threshold {
        put_varint(&mut out, body.len() as i32 + 1);
        out.push(0);
        out.extend_from_slice(body);
    } else {
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        z.write_all(body).unwrap();
        let comp = z.finish().unwrap();
        let mut inner = Vec::with_capacity(comp.len() + 5);
        put_varint(&mut inner, body.len() as i32);
        inner.extend_from_slice(&comp);
        put_varint(&mut out, inner.len() as i32);
        out.extend_from_slice(&inner);
    }
    out
}

/// `frame` 와 같은 프레임인데 본문이 여러 조각일 때 — 이어 붙이는 복사·압축을 쓰기 스레드가 한다.
/// `head` 에는 본문 앞부분(패킷 id·청크 표·본문 길이 varint)이 들어 있고, 이어서 조각들이 온다.
pub fn frame_parts(head: &[u8], parts: &[std::sync::Arc<Vec<u8>>], threshold: i32) -> Vec<u8> {
    let n: usize = head.len() + parts.iter().map(|p| p.len()).sum::<usize>();
    let mut out = Vec::with_capacity(n + 8);
    if threshold < 0 {
        put_varint(&mut out, n as i32);
        out.extend_from_slice(head);
        for p in parts {
            out.extend_from_slice(p);
        }
    } else if (n as i32) < threshold {
        put_varint(&mut out, n as i32 + 1);
        out.push(0);
        out.extend_from_slice(head);
        for p in parts {
            out.extend_from_slice(p);
        }
    } else {
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        z.write_all(head).unwrap();
        for p in parts {
            z.write_all(p).unwrap();
        }
        let comp = z.finish().unwrap();
        let mut inner = Vec::with_capacity(comp.len() + 5);
        put_varint(&mut inner, n as i32);
        inner.extend_from_slice(&comp);
        put_varint(&mut out, inner.len() as i32);
        out.extend_from_slice(&inner);
    }
    out
}

/// 채팅 JSON 한 줄 (fa ChatComponentText)
pub fn chat_json(text: &str) -> String {
    serde_json::json!({ "text": text }).to_string()
}

pub fn chat_json_color(text: &str, color: &str) -> String {
    serde_json::json!({ "text": text, "color": color }).to_string()
}

pub fn translate_json(key: &str, with: &[&str]) -> String {
    serde_json::json!({ "translate": key, "with": with }).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pos_and_varint_roundtrip() {
        let mut o = Out::default();
        o.pos(-30000000 + 1, 255, 12345).varint(-1).varint(300);
        let mut b = Buf::new(&o.0);
        assert_eq!(b.pos().unwrap(), (-29999999, 255, 12345));
        assert_eq!(b.varint().unwrap(), -1);
        assert_eq!(b.varint().unwrap(), 300);
    }
    #[test]
    fn frame_roundtrip_compressed() {
        let body: Vec<u8> = (0..1000u32).map(|i| (i % 7) as u8).collect();
        for t in [-1, 256] {
            let f = frame(&body, t);
            assert_eq!(read_packet(&mut &f[..], t).unwrap(), body);
        }
        let small = frame(&[1, 2, 3], 256);
        assert_eq!(read_packet(&mut &small[..], 256).unwrap(), vec![1, 2, 3]);
    }
    #[test]
    fn slot_with_nbt() {
        let mut t = Compound::new();
        t.set("x", nbt::Tag::Int(1));
        let it = Item { id: 276, count: 1, damage: 3, tag: Some(t) };
        let mut o = Out::default();
        o.slot(Some(&it)).slot(None).u8(9);
        let mut b = Buf::new(&o.0);
        assert_eq!(b.slot().unwrap(), Some(it));
        assert_eq!(b.slot().unwrap(), None);
        assert_eq!(b.u8().unwrap(), 9);
    }
}
