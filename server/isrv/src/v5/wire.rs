//! 접속 절차 메시지 (mods-v5.md §3). 모두 플러그인 메시지(S3F/C17) 본문, 첫 바이트 = 종류.
//!
//! `gesshoku:reg`
//! | 방향 | 종류 | 내용 |
//! |---|---|---|
//! | S→C | 0x00 Hello | 판 u8(=1) · 모드 수 varint · (id str · 판 str · sha256 32 · 등록 해시 32 · 표시 u8(bit0 月蝕 서명) · 서명 JSON str)… · 표 수 varint · (이름 str · 번호 u16 · 없음 u8)… |
//! | C→S | 0x01 Ready | 모드 수 varint · (id str · 등록 해시 32)… — 클라가 다시 매핑을 끝냄. 서버는 해시를 다시 대조하고 청크를 보내기 시작 |
//! | C→S | 0x02 Refuse | 까닭 str — 받기를 거절함 (곧 끊는다) |
//!
//! `gesshoku:modfetch`
//! | 방향 | 종류 | 내용 |
//! |---|---|---|
//! | C→S | 0x00 Want | 수 varint · sha256 32… |
//! | S→C | 0x01 Part | sha256 32 · 전체 u32 · 시작 u32 · 길이 varint · 바이트 |
//! | S→C | 0x02 Gone | sha256 32 — 서버가 그 파일을 보내지 않는다 |
//!
//! 문자열 = varint 길이 + UTF-8 (마크 형식). 정수는 빅엔디언.

pub const PROTO: u8 = 1;
/// Part 하나의 최대 바이트 (S3F 한도 1 MiB 보다 훨씬 작게)
pub const PART: usize = 30_000;
/// 받는 모드 파일 하나 최대 (클라 res 한도 8 MiB + 코드)
pub const MAX_WASM: usize = 16 << 20;

pub const HELLO: u8 = 0x00;
pub const READY: u8 = 0x01;
pub const REFUSE: u8 = 0x02;
pub const WANT: u8 = 0x00;
pub const PART_MSG: u8 = 0x01;
pub const GONE: u8 = 0x02;

#[derive(Default)]
pub struct W(pub Vec<u8>);

impl W {
    pub fn u8(&mut self, v: u8) -> &mut Self {
        self.0.push(v);
        self
    }
    pub fn u16(&mut self, v: u16) -> &mut Self {
        self.0.extend_from_slice(&v.to_be_bytes());
        self
    }
    pub fn u32(&mut self, v: u32) -> &mut Self {
        self.0.extend_from_slice(&v.to_be_bytes());
        self
    }
    pub fn varint(&mut self, v: u32) -> &mut Self {
        let mut v = v;
        loop {
            if v & !0x7F == 0 {
                self.0.push(v as u8);
                return self;
            }
            self.0.push((v as u8 & 0x7F) | 0x80);
            v >>= 7;
        }
    }
    pub fn bytes(&mut self, b: &[u8]) -> &mut Self {
        self.0.extend_from_slice(b);
        self
    }
    pub fn str(&mut self, s: &str) -> &mut Self {
        self.varint(s.len() as u32).bytes(s.as_bytes())
    }
}

pub struct R<'a> {
    b: &'a [u8],
    p: usize,
}

impl<'a> R<'a> {
    pub fn new(b: &'a [u8]) -> Self {
        R { b, p: 0 }
    }
    pub fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let e = self.p.checked_add(n).filter(|&e| e <= self.b.len()).ok_or("메시지가 짧다")?;
        let s = &self.b[self.p..e];
        self.p = e;
        Ok(s)
    }
    pub fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    pub fn u16(&mut self) -> Result<u16, String> {
        let s = self.take(2)?;
        Ok(u16::from_be_bytes([s[0], s[1]]))
    }
    pub fn u32(&mut self) -> Result<u32, String> {
        let s = self.take(4)?;
        Ok(u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
    }
    pub fn varint(&mut self) -> Result<u32, String> {
        let mut v = 0u32;
        for i in 0..5 {
            let c = self.u8()?;
            v |= ((c & 0x7F) as u32) << (7 * i);
            if c & 0x80 == 0 {
                return Ok(v);
            }
        }
        Err("varint 가 깨졌다".into())
    }
    pub fn arr32(&mut self) -> Result<[u8; 32], String> {
        Ok(self.take(32)?.try_into().unwrap())
    }
    pub fn str(&mut self, max: usize) -> Result<String, String> {
        let n = self.varint()? as usize;
        if n > max {
            return Err("문자열이 너무 길다".into());
        }
        String::from_utf8(self.take(n)?.to_vec()).map_err(|_| "UTF-8 이 아니다".into())
    }
    pub fn count(&mut self, max: usize) -> Result<usize, String> {
        let n = self.varint()? as usize;
        if n > max {
            return Err("개수가 너무 많다".into());
        }
        Ok(n)
    }
    pub fn end(&self) -> Result<(), String> {
        if self.p == self.b.len() { Ok(()) } else { Err("메시지 끝에 남는 바이트".into()) }
    }
}

/// Hello 의 모드 한 줄
#[derive(Clone, Debug, PartialEq)]
pub struct ModLine {
    pub id: String,
    pub version: String,
    pub sha256: [u8; 32],
    pub reg_hash: [u8; 32],
    /// 서버가 가진 서명 파일이 있다 (클라가 月蝕 키로 다시 확인한다 — 서버 말을 믿지 않는다)
    pub signed: bool,
    pub sig_json: String,
}

/// Hello 의 번호표 한 줄
#[derive(Clone, Debug, PartialEq)]
pub struct TableLine {
    pub name: String,
    pub num: u16,
    /// 모드가 빠져 자리표시인 번호
    pub missing: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hello {
    pub mods: Vec<ModLine>,
    pub table: Vec<TableLine>,
}

pub const MAX_MODS: usize = 256;
pub const MAX_TABLE: usize = 32768;

impl Hello {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = W::default();
        w.u8(HELLO).u8(PROTO).varint(self.mods.len() as u32);
        for m in &self.mods {
            w.str(&m.id).str(&m.version).bytes(&m.sha256).bytes(&m.reg_hash).u8(m.signed as u8).str(&m.sig_json);
        }
        w.varint(self.table.len() as u32);
        for t in &self.table {
            w.str(&t.name).u16(t.num).u8(t.missing as u8);
        }
        w.0
    }

    pub fn decode(b: &[u8]) -> Result<Hello, String> {
        let mut r = R::new(b);
        if r.u8()? != HELLO {
            return Err("Hello 가 아니다".into());
        }
        let v = r.u8()?;
        if v != PROTO {
            return Err(format!("gesshoku:reg 판 {v} 를 모른다"));
        }
        let n = r.count(MAX_MODS)?;
        let mut mods = Vec::with_capacity(n);
        for _ in 0..n {
            mods.push(ModLine { id: r.str(32)?, version: r.str(64)?, sha256: r.arr32()?, reg_hash: r.arr32()?, signed: r.u8()? & 1 != 0, sig_json: r.str(8192)? });
        }
        let n = r.count(MAX_TABLE)?;
        let mut table = Vec::with_capacity(n);
        for _ in 0..n {
            table.push(TableLine { name: r.str(100)?, num: r.u16()?, missing: r.u8()? & 1 != 0 });
        }
        r.end()?;
        Ok(Hello { mods, table })
    }
}

pub fn ready(hashes: &[(String, [u8; 32])]) -> Vec<u8> {
    let mut w = W::default();
    w.u8(READY).varint(hashes.len() as u32);
    for (id, h) in hashes {
        w.str(id).bytes(h);
    }
    w.0
}

pub fn decode_ready(b: &[u8]) -> Result<Vec<(String, [u8; 32])>, String> {
    let mut r = R::new(b);
    if r.u8()? != READY {
        return Err("Ready 가 아니다".into());
    }
    let n = r.count(MAX_MODS)?;
    let mut v = Vec::with_capacity(n);
    for _ in 0..n {
        v.push((r.str(32)?, r.arr32()?));
    }
    r.end()?;
    Ok(v)
}

pub fn refuse(why: &str) -> Vec<u8> {
    let mut w = W::default();
    w.u8(REFUSE).str(why);
    w.0
}

/// Refuse 의 까닭 (형식이 틀리면 None)
pub fn decode_refuse(b: &[u8]) -> Option<String> {
    let mut r = R::new(b);
    if r.u8().ok()? != REFUSE {
        return None;
    }
    let why = r.str(1024).ok()?;
    r.end().ok()?;
    Some(why)
}

pub fn want(shas: &[[u8; 32]]) -> Vec<u8> {
    let mut w = W::default();
    w.u8(WANT).varint(shas.len() as u32);
    for s in shas {
        w.bytes(s);
    }
    w.0
}

pub fn decode_want(b: &[u8]) -> Result<Vec<[u8; 32]>, String> {
    let mut r = R::new(b);
    if r.u8()? != WANT {
        return Err("Want 가 아니다".into());
    }
    let n = r.count(MAX_MODS)?;
    let v = (0..n).map(|_| r.arr32()).collect::<Result<Vec<_>, _>>()?;
    r.end()?;
    Ok(v)
}

/// 파일 하나 → Part 메시지들
pub fn parts(sha: &[u8; 32], wasm: &[u8]) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let total = wasm.len() as u32;
    let mut off = 0usize;
    loop {
        let end = (off + PART).min(wasm.len());
        let mut w = W::default();
        w.u8(PART_MSG).bytes(sha).u32(total).u32(off as u32).varint((end - off) as u32).bytes(&wasm[off..end]);
        out.push(w.0);
        off = end;
        if off >= wasm.len() {
            return out;
        }
    }
}

pub fn gone(sha: &[u8; 32]) -> Vec<u8> {
    let mut w = W::default();
    w.u8(GONE).bytes(sha);
    w.0
}

/// S→C modfetch 메시지
#[derive(Debug, PartialEq)]
pub enum Fetch<'a> {
    Part { sha: [u8; 32], total: u32, offset: u32, data: &'a [u8] },
    Gone([u8; 32]),
}

pub fn decode_fetch(b: &[u8]) -> Result<Fetch<'_>, String> {
    let mut r = R::new(b);
    match r.u8()? {
        PART_MSG => {
            let sha = r.arr32()?;
            let total = r.u32()?;
            let offset = r.u32()?;
            let n = r.count(PART)?;
            let data = r.take(n)?;
            r.end()?;
            if total as usize > MAX_WASM || offset as usize + n > total as usize {
                return Err("모드 조각 범위가 틀렸다".into());
            }
            Ok(Fetch::Part { sha, total, offset, data })
        }
        GONE => {
            let s = r.arr32()?;
            r.end()?;
            Ok(Fetch::Gone(s))
        }
        k => Err(format!("modfetch 종류 {k} 를 모른다")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hello_왕복() {
        let h = Hello {
            mods: vec![ModLine { id: "ex".into(), version: "1.0".into(), sha256: [1; 32], reg_hash: [2; 32], signed: true, sig_json: "{}".into() }],
            table: vec![TableLine { name: "ex:ore".into(), num: 256, missing: false }, TableLine { name: "old:x".into(), num: 257, missing: true }],
        };
        assert_eq!(Hello::decode(&h.encode()).unwrap(), h);
        let r = ready(&[("ex".into(), [3; 32])]);
        assert_eq!(decode_ready(&r).unwrap(), vec![("ex".to_string(), [3; 32])]);
        assert_eq!(decode_want(&want(&[[9; 32]])).unwrap(), vec![[9; 32]]);
    }

    #[test]
    fn 조각_나누기() {
        let data: Vec<u8> = (0..70_000u32).map(|i| i as u8).collect();
        let ps = parts(&[7; 32], &data);
        assert_eq!(ps.len(), 3);
        let mut got = vec![0u8; data.len()];
        for p in &ps {
            match decode_fetch(p).unwrap() {
                Fetch::Part { total, offset, data: d, .. } => {
                    assert_eq!(total as usize, data.len());
                    got[offset as usize..offset as usize + d.len()].copy_from_slice(d);
                }
                _ => panic!(),
            }
        }
        assert_eq!(got, data);
        // 빈 파일도 조각 하나
        assert_eq!(parts(&[0; 32], &[]).len(), 1);
    }
}
