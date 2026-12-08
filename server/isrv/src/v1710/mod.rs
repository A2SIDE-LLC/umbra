//! 1.7.10 서버 와이어 (프로토콜 5) — 연결 경계 번역. 게임 코드는 늘 1.8.9 본문을 만들고 읽는다.
//! - 보내기(S→C) `Down`: 쓰기 스레드가 1.8.9 패킷을 보내기 직전 1.7.10 패킷 0개 이상으로 고쳐 쓴다.
//! - 받기(C→S) `Up`: 읽기 스레드가 받은 1.7.10 패킷을 같은 뜻의 1.8.9 본문으로 고쳐 서버 스레드에 넘긴다.
//! 클라 레인 `src/ver/v1710` (받기 1.7→1.8, 보내기 →1.7)의 정확히 거꾸로다. 형식 표: docs/lanes/v1710.md,
//! 서버 쪽 차이: docs/lanes/isrv-versions.md §5.
//!
//! 대조한 정품 (1.7.10 난독 이름, 역공학 작업본): 패킷 쓰기 b(et)·읽기 a(et) —
//! S→C gw hd gj ih hz ig ib hs fu hu hp gc gb ij fw fz ga fx hy hq hf hg hi hh ik ht gt hx hw in hr ia il gx gz gk gh gg ge gu ha hc hb
//! gv fy gn gm gq go gp gl ii he gf hj gd ho hk gi ic ie hv id gr gs, C→S jc ir ja jd je jf jg ji jo jl ip jj jk iy ix iv jm iw jn jh iq iu is iz,
//! 청크 gx.a(apx, boolean, int)·gz(List) (Deflater(-1)), 메타 te(모르는 번호 무시·같은 번호 다른 종류는 형변환 예외),
//! 서버 nh(C→S 처리: ip 동작 1 만 휘두르기, MC| 채널), oi(탭 목록 ho 이름 단위·핑 1000/9999), mw.a(String)(MC|RPack),
//! 1.7 nh.a(double…) S08 = `new fu(x, y + 1.62F, z, yaw, pitch, false)`, 가구 ContainerFurnace(1.7 aif.b(int,int) 속성 0 요리 1 연료 2 연료 전체).
//! 1.8.9 쪽 짝(정품 역공학 작업본): 같은 번호 패킷 클래스 (docs/lanes/v1710.md 표).

use crate::proto::{put_varint, Buf};
use std::collections::HashMap;
use std::io::{self, Read, Write};

#[cfg(test)]
mod tests;
#[cfg(test)]
mod mods_tests;

fn bad(m: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, m.to_string())
}

const S: usize = 32767;

fn w16(o: &mut Vec<u8>, v: i16) {
    o.extend_from_slice(&v.to_be_bytes());
}
fn w32(o: &mut Vec<u8>, v: i32) {
    o.extend_from_slice(&v.to_be_bytes());
}
fn put_string(o: &mut Vec<u8>, s: &str) {
    put_varint(o, s.len() as i32);
    o.extend_from_slice(s.as_bytes());
}
fn pos_i(o: &mut Vec<u8>, (x, y, z): (i32, i32, i32)) {
    w32(o, x);
    w32(o, y);
    w32(o, z);
}
/// 1.7 의 「int x, ubyte y, int z」
fn pos_b(o: &mut Vec<u8>, (x, y, z): (i32, i32, i32)) {
    w32(o, x);
    o.push(y as u8);
    w32(o, z);
}
/// 1.7 의 「int x, short y, int z」
fn pos_s(o: &mut Vec<u8>, (x, y, z): (i32, i32, i32)) {
    w32(o, x);
    w16(o, y as i16);
    w32(o, z);
}
fn pack_pos(x: i32, y: i32, z: i32) -> i64 {
    ((x as i64 & 0x3FFFFFF) << 38) | ((y as i64 & 0xFFF) << 26) | (z as i64 & 0x3FFFFFF)
}
fn pkt(id: i32) -> Vec<u8> {
    let mut v = Vec::with_capacity(32);
    put_varint(&mut v, id);
    v
}

// ───────────────────────── 블록 (1.8 에만 있는 상태 → 1.7) ─────────────────────────

/// 1.8.9 블록 상태(id<<4|meta) → 1.7.10 에도 있는 상태. 1.7 서버는 이런 블록을 만들지 않지만(ver::has_block),
/// 1.8 에서 만든 세계를 1.7 서버로 열면 남아 있다 → 1.7 클라가 모르는 id 로 깨지지 않게 가까운 1.7 블록으로 보낸다.
/// **정품에 없는 경우의 우리 안전장치** (정품 1.7 서버는 1.8 세계를 못 연다).
pub fn block_down(state: u16) -> u16 {
    let (id, m) = (state >> 4, state & 15);
    let (nid, nm) = match id {
        // 돌 변종 1~6 (화강암·섬록암·안산암 + 간 것) → 돌
        1 if m != 0 => (1, 0),
        // 젖은 스펀지
        19 => (19, 0),
        165 => (35, 5),        // 슬라임 → 연두 양털
        166 => (20, 0),        // 장벽 → 유리 (부딪히는 블록이라 공기 대신)
        167 => (96, m),        // 철 다락문 → 나무 다락문 (같은 메타 꼴)
        168 => (98, 0),        // 프리즈머린 → 석재 벽돌
        169 => (89, 0),        // 바다 랜턴 → 발광석
        176 | 177 => (0, 0),   // 현수막 → 공기
        178 => (151, m),       // 반전 햇빛 감지기
        179 => (24, m),        // 붉은 사암
        180 => (128, m),       // 붉은 사암 계단
        181 => (43, 1),        // 붉은 사암 겹반블록 → 사암 겹반블록
        182 => (44, (m & 8) | 1), // 붉은 사암 반블록 → 사암 반블록 (위/아래 유지)
        183..=187 => (107, m), // 나무 종류 울타리 문 → 울타리 문
        188..=192 => (85, 0),  // 나무 종류 울타리 → 울타리
        193..=197 => (64, m),  // 나무 종류 문 → 참나무 문
        _ => return state,
    };
    nid << 4 | nm
}

// ───────────────────────── 슬롯·NBT ─────────────────────────

/// 1.8 원본 루트 NBT(TAG_End 0 = 없음)를 읽어 1.7 (short 길이 + gzip, -1 = 없음) 로
fn nbt18_to17(b: &mut Buf, o: &mut Vec<u8>) -> io::Result<()> {
    let (tag, used) = crate::nbt::read_net(b.rest_peek())?;
    b.p += used;
    match tag {
        None => w16(o, -1),
        Some(t) => {
            let raw = crate::nbt::write(&t);
            let mut z = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
            z.write_all(&raw)?;
            let z = z.finish()?;
            w16(o, z.len() as i16);
            o.extend_from_slice(&z);
        }
    }
    Ok(())
}

/// 1.7 NBT (short 길이 + gzip) → 1.8 원본 루트 (없으면 TAG_End 0)
fn nbt17_to18(b: &mut Buf, o: &mut Vec<u8>) -> io::Result<()> {
    let n = b.i16()?;
    if n < 0 {
        o.push(0);
        return Ok(());
    }
    let z = b.take(n as usize)?;
    let mut raw = Vec::new();
    // 1.7 du.a(byte[], ds(2097152)): GZIP, 2 MB 상한
    flate2::read::GzDecoder::new(z).take(2_097_152).read_to_end(&mut raw)?;
    if raw.is_empty() {
        o.push(0)
    } else {
        o.extend_from_slice(&raw)
    }
    Ok(())
}

/// 1.8 슬롯 (em.i) → 1.7 슬롯 (et.a(add))
pub fn slot18_to17(b: &mut Buf, o: &mut Vec<u8>) -> io::Result<()> {
    let id = b.i16()?;
    w16(o, id);
    if id < 0 {
        return Ok(());
    }
    o.push(b.u8()?);
    w16(o, b.i16()?);
    nbt18_to17(b, o)
}

/// 1.7 슬롯 (et.c) → 1.8 슬롯
pub fn slot17_to18(b: &mut Buf, o: &mut Vec<u8>) -> io::Result<()> {
    let id = b.i16()?;
    w16(o, id);
    if id < 0 {
        return Ok(());
    }
    o.push(b.u8()?);
    w16(o, b.i16()?);
    nbt17_to18(b, o)
}

// ───────────────────────── 채팅 JSON → 맨 글자 ─────────────────────────

/// 1.8 이 JSON 으로 보내는 곳(표지판 줄·창 제목) 중 1.7 이 맨 글자를 받는 곳: 글자만 이어 붙인다 (색·꾸밈은 버림).
fn json_plain(s: &str) -> String {
    fn walk(v: &serde_json::Value, out: &mut String) {
        match v {
            serde_json::Value::String(s) => out.push_str(s),
            serde_json::Value::Array(a) => a.iter().for_each(|x| walk(x, out)),
            serde_json::Value::Object(m) => {
                if let Some(t) = m.get("text").and_then(|t| t.as_str()) {
                    out.push_str(t);
                } else if let Some(t) = m.get("translate").and_then(|t| t.as_str()) {
                    out.push_str(t);
                }
                if let Some(e) = m.get("extra") {
                    walk(e, out);
                }
            }
            _ => {}
        }
    }
    match serde_json::from_str::<serde_json::Value>(s) {
        Ok(v) => {
            let mut o = String::new();
            walk(&v, &mut o);
            o
        }
        Err(_) => s.to_string(),
    }
}

/// 1.8 클라가 표지판 줄을 보내는 꼴 = Gson 문자열 (htmlSafe)
fn json_string(s: &str) -> String {
    crate::gson::quote_str(s)
}

// ───────────────────────── 엔티티 종류 (메타 번호 차이용) ─────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Player,
    Mob(u8),
    Obj(u8),
}

/// EntityAgeable 을 잇는 몹 (1.7 12 = int 나이, 1.8 = byte). 90 돼지 91 양 92 소 93 닭 95 늑대 96 버섯소 98 오실롯 100 말 120 주민
fn ageable(m: u8) -> bool {
    matches!(m, 90 | 91 | 92 | 93 | 95 | 96 | 98 | 100 | 120)
}

/// 1.7 에 없는 몹 종류 (1.8 pm EntityList 추가분): 30 갑옷 거치대(몹 번호로는 안 옴), 67 엔더마이트, 68 수호자, 101 토끼
pub fn mob_missing(kind: u8) -> bool {
    matches!(kind, 30 | 67 | 68 | 101)
}

/// 1.7 에 없는 물체 종류 (S0E): 78 갑옷 거치대
pub fn obj_missing(kind: u8) -> bool {
    kind == 78
}

// ───────────────────────── 보내기: 1.8 → 1.7 ─────────────────────────

/// 한 접속의 1.8 → 1.7 고쳐 쓰기 상태 (쓰기 스레드 하나만 만진다)
#[derive(Default)]
pub struct Down {
    /// 하늘빛 판정(길이로 못 가를 때)용 차원
    dim: i32,
    /// 엔티티 종류 (메타 번호 차이)
    kinds: HashMap<i32, Kind>,
    /// 1.7 에 없어서 생성을 버린 엔티티 (뒤따르는 패킷도 버린다)
    hidden: std::collections::HashSet<i32>,
    /// S38 UUID → (이름, 속성(이름, 값, 서명)) — 1.7 S38 은 이름 단위, S0C 는 이름·속성을 직접 싣는다
    profiles: HashMap<u128, (String, Vec<(String, String, Option<String>)>)>,
    /// 열린 창 번호 → 1.7 종류 번호 (창 속성 번호 차이)
    windows: HashMap<u8, u8>,
    /// 로그인 성공(S02, 로그인 단계 — 1.7 js 와 같은 형식)을 보냈는지. 그 전에는 그대로 보낸다
    pub play: bool,
}

impl Down {
    pub fn new() -> Down {
        Down::default()
    }

    /// 1.8.9 패킷(id 포함) → 1.7.10 패킷(id 포함) 0개 이상
    pub fn down(&mut self, pkt18: &[u8]) -> Vec<Vec<u8>> {
        if !self.play {
            // 로그인 단계: S02 로그인 성공(UUID 문자열·이름 — 1.7 js 같음)까지 그대로
            if Buf::new(pkt18).varint().ok() == Some(0x02) {
                self.play = true;
            }
            return vec![pkt18.to_vec()];
        }
        match self.try_down(pkt18) {
            Ok(v) => v,
            Err(e) => {
                let id = Buf::new(pkt18).varint().unwrap_or(-1);
                eprintln!("[isrv 1.7.10] S{id:02X} 번역 실패 (버림): {e}");
                Vec::new()
            }
        }
    }

    fn eid_hidden(&self, body: &[u8]) -> bool {
        !self.hidden.is_empty() && Buf::new(body).varint().is_ok_and(|e| self.hidden.contains(&e))
    }

    fn try_down(&mut self, pkt18: &[u8]) -> io::Result<Vec<Vec<u8>>> {
        let mut b = Buf::new(pkt18);
        let id = b.varint()?;
        let body = &pkt18[b.p..];
        let mut o = pkt(id);
        match id {
            // gn varint → gw int
            0x00 => w32(&mut o, b.varint()?),
            // gt → hd: 끝 reducedDebugInfo 없음
            0x01 => {
                w32(&mut o, b.i32()?);
                o.push(b.u8()?);
                let dim = b.i8()?;
                self.dim = dim as i32;
                o.push(dim as u8);
                o.push(b.u8()?);
                o.push(b.u8()?);
                let ty = b.string(16)?;
                // 1.7 ahm 에 없는 「customized」 → 1.7 ahm.a(String) 이 null → 기본 (클라가 같은 처리)
                put_string(&mut o, if ty == "customized" { "default" } else { &ty });
            }
            // fy → gj: 위치 byte 없음. 2 = 액션바는 1.7 에 없다 (버림)
            0x02 => {
                let json = b.string(S)?;
                let pos = b.u8().unwrap_or(0);
                if pos == 2 {
                    return Ok(vec![]);
                }
                put_string(&mut o, &json);
            }
            0x03 | 0x07 | 0x09 | 0x0B | 0x11 | 0x1A | 0x1B | 0x27 | 0x29 | 0x2B | 0x2C | 0x2E | 0x32 | 0x37 | 0x39 | 0x3A | 0x3D | 0x40 => {
                if id == 0x07 {
                    self.dim = Buf::new(body).i32()?;
                }
                if matches!(id, 0x1A | 0x1B | 0x0B | 0x11) && self.hidden_first(id, body) {
                    return Ok(vec![]);
                }
                if id == 0x2E {
                    if let Some(&w) = body.first() {
                        self.windows.remove(&w);
                    }
                }
                o.extend_from_slice(body);
            }
            // hn → hz: int eid, short, 1.7 슬롯
            0x04 => {
                let e = b.varint()?;
                if self.hidden.contains(&e) {
                    return Ok(vec![]);
                }
                w32(&mut o, e);
                w16(&mut o, b.i16()?);
                slot18_to17(&mut b, &mut o)?;
            }
            // ht → ig: BlockPos → int x,y,z
            0x05 => pos_i(&mut o, b.pos()?),
            // hp → ib: 배고픔 varint → short
            0x06 => {
                o.extend_from_slice(b.take(4)?);
                w16(&mut o, b.varint()? as i16);
                o.extend_from_slice(b.take(4)?);
            }
            // fi → fu: y = 발 + 1.62F (1.7 nh.a(double…)), 늘 절대, 끝 onGround false
            0x08 => {
                let (x, y, z) = (b.f64()?, b.f64()?, b.f64()?);
                let (yaw, pitch) = (b.f32()?, b.f32()?);
                let flags = b.u8()?;
                if flags != 0 {
                    eprintln!("[isrv 1.7.10] S08 상대 깃발 {flags:#x} 은 1.7 에 없음 — 절대 값으로 보냄");
                }
                for v in [x, y + 1.62f32 as f64, z] {
                    o.extend_from_slice(&v.to_be_bytes());
                }
                o.extend_from_slice(&yaw.to_be_bytes());
                o.extend_from_slice(&pitch.to_be_bytes());
                o.push(0);
            }
            // ha → hp: int eid, int x, ubyte y, int z
            0x0A => {
                w32(&mut o, b.varint()?);
                pos_b(&mut o, b.pos()?);
            }
            // fp → gb: UUID 문자열·이름·속성(S38 에서 기억)
            0x0C => {
                let eid = b.varint()?;
                let uuid = u128::from_be_bytes(b.take(16)?.try_into().unwrap());
                let (name, props) = self.profiles.get(&uuid).cloned().unwrap_or_default();
                self.kinds.insert(eid, Kind::Player);
                put_varint(&mut o, eid);
                put_string(&mut o, &crate::level::uuid_string(uuid));
                put_string(&mut o, &name);
                put_varint(&mut o, props.len() as i32);
                for (k, v, s) in &props {
                    put_string(&mut o, k);
                    put_string(&mut o, v);
                    // 1.7 gb.b: 서명을 늘 쓴다 (없는 속성은 오프라인이라 애초에 없음)
                    put_string(&mut o, s.as_deref().unwrap_or(""));
                }
                o.extend_from_slice(b.take(12 + 2 + 2)?);
                self.meta(&mut b, &mut o, Kind::Player)?;
            }
            // hy → ij: int, int
            0x0D => {
                w32(&mut o, b.varint()?);
                w32(&mut o, b.varint()?);
            }
            // fk → fw: 같은 순서, 속도는 data > 0 일 때만 (1.7 fw.a). 떨어지는 블록(70) data: 1.8 상태 id → 1.7 id | meta<<16
            0x0E => {
                let eid = b.varint()?;
                let kind = b.u8()?;
                if obj_missing(kind) {
                    self.hidden.insert(eid);
                    return Ok(vec![]);
                }
                self.hidden.remove(&eid);
                self.kinds.insert(eid, Kind::Obj(kind));
                put_varint(&mut o, eid);
                o.push(kind);
                o.extend_from_slice(b.take(12 + 2)?);
                let mut data = b.i32()?;
                let vel = if data != 0 { Some(b.take(6)?) } else { None };
                if kind == 70 {
                    let raw = data as u16;
                    let st = block_down(((raw & 4095) << 4) | ((raw >> 12) & 15)) as i32;
                    data = (st >> 4) | (st & 15) << 16;
                }
                w32(&mut o, data);
                if data > 0 {
                    o.extend_from_slice(vel.unwrap_or(&[0; 6]));
                }
            }
            // fn → fz: 같은 형식, 메타 번호 차이
            0x0F => {
                let eid = b.varint()?;
                let kind = b.u8()?;
                if mob_missing(kind) {
                    self.hidden.insert(eid);
                    return Ok(vec![]);
                }
                self.hidden.remove(&eid);
                self.kinds.insert(eid, Kind::Mob(kind));
                put_varint(&mut o, eid);
                o.push(kind);
                o.extend_from_slice(b.take(12 + 3 + 6)?);
                self.meta(&mut b, &mut o, Kind::Mob(kind))?;
            }
            // fo → ga: BlockPos → int x,y,z, ubyte 방향 → int
            0x10 => {
                let eid = b.varint()?;
                self.kinds.insert(eid, Kind::Obj(83));
                put_varint(&mut o, eid);
                put_string(&mut o, &b.string(13)?);
                pos_i(&mut o, b.pos()?);
                w32(&mut o, b.u8()? as i32);
            }
            // hm → hy: int eid
            0x12 => {
                let e = b.varint()?;
                if self.hidden.contains(&e) {
                    return Ok(vec![]);
                }
                w32(&mut o, e);
                o.extend_from_slice(b.take(6)?);
            }
            // hb → hq: byte 수 + int — 128 개가 넘으면 나눈다
            0x13 => {
                let n = b.varint()?.max(0) as usize;
                let mut ids = Vec::with_capacity(n);
                for _ in 0..n {
                    let e = b.varint()?;
                    self.kinds.remove(&e);
                    if !self.hidden.remove(&e) {
                        ids.push(e);
                    }
                }
                let mut out = Vec::new();
                for ch in ids.chunks(127) {
                    let mut p = pkt(0x13);
                    p.push(ch.len() as u8);
                    for e in ch {
                        w32(&mut p, *e);
                    }
                    out.push(p);
                }
                return Ok(out);
            }
            0x14 => {
                let e = b.varint()?;
                if self.hidden.contains(&e) {
                    return Ok(vec![]);
                }
                w32(&mut o, e);
            }
            // gv 안 클래스 → hg/hi/hh: int eid, 끝 onGround 없음
            0x15 | 0x16 | 0x17 => {
                let e = b.varint()?;
                if self.hidden.contains(&e) {
                    return Ok(vec![]);
                }
                w32(&mut o, e);
                let n = match id {
                    0x15 => 3,
                    0x16 => 2,
                    _ => 5,
                };
                o.extend_from_slice(b.take(n)?);
            }
            // hz → ik: int eid, onGround 없음
            0x18 => {
                let e = b.varint()?;
                if self.hidden.contains(&e) {
                    return Ok(vec![]);
                }
                w32(&mut o, e);
                o.extend_from_slice(b.take(14)?);
            }
            // hf → ht: int eid
            0x19 => {
                let e = b.varint()?;
                if self.hidden.contains(&e) {
                    return Ok(vec![]);
                }
                w32(&mut o, e);
                o.push(b.u8()?);
            }
            // hk → hw: int eid + 메타
            0x1C => {
                let e = b.varint()?;
                if self.hidden.contains(&e) {
                    return Ok(vec![]);
                }
                w32(&mut o, e);
                let k = self.kinds.get(&e).copied().unwrap_or(Kind::Obj(0));
                self.meta(&mut b, &mut o, k)?;
            }
            // ib → in: int eid, byte, byte, short 시간 (입자 숨김 없음)
            0x1D => {
                let e = b.varint()?;
                if self.hidden.contains(&e) {
                    return Ok(vec![]);
                }
                w32(&mut o, e);
                o.push(b.u8()?);
                o.push(b.u8()?);
                w16(&mut o, b.varint()?.clamp(-32768, 32767) as i16);
            }
            // hc → hr: int eid
            0x1E => {
                w32(&mut o, b.varint()?);
                o.push(b.u8()?);
            }
            // ho → ia: float, short 레벨, short 총량
            0x1F => {
                o.extend_from_slice(b.take(4)?);
                w16(&mut o, b.varint()? as i16);
                w16(&mut o, b.varint()? as i16);
            }
            // ia → il: int eid, 수정자 수 short
            0x20 => {
                let e = b.varint()?;
                if self.hidden.contains(&e) {
                    return Ok(vec![]);
                }
                w32(&mut o, e);
                let n = b.i32()?;
                w32(&mut o, n);
                for _ in 0..n.clamp(0, 4096) {
                    put_string(&mut o, &b.string(64)?);
                    o.extend_from_slice(b.take(8)?);
                    let m = b.varint()?.max(0);
                    w16(&mut o, m as i16);
                    for _ in 0..m {
                        o.extend_from_slice(b.take(16 + 8 + 1)?);
                    }
                }
            }
            0x21 => return self.chunk(&mut b),
            // fz → gk: int cx, cz, ushort 수, int 길이, (short 위치, short id<<4|meta)
            0x22 => {
                o.extend_from_slice(b.take(8)?);
                let n = b.varint()?.max(0) as usize;
                let mut rec = Vec::with_capacity(n * 4);
                for _ in 0..n {
                    rec.extend_from_slice(&b.u16()?.to_be_bytes());
                    rec.extend_from_slice(&block_down(b.varint()? as u16).to_be_bytes());
                }
                o.extend_from_slice(&(n as u16).to_be_bytes());
                w32(&mut o, rec.len() as i32);
                o.extend_from_slice(&rec);
            }
            // fv → gh: int x, ubyte y, int z, varint id, ubyte meta
            0x23 => {
                pos_b(&mut o, b.pos()?);
                let st = block_down(b.varint()? as u16);
                put_varint(&mut o, (st >> 4) as i32);
                o.push((st & 15) as u8);
            }
            // fu → gg: int x, short y, int z, ubyte, ubyte, varint 블록
            0x24 => {
                pos_s(&mut o, b.pos()?);
                o.push(b.u8()?);
                o.push(b.u8()?);
                let blk = b.varint()?;
                put_varint(&mut o, (block_down((blk as u16) << 4) >> 4) as i32);
            }
            // fs → ge: varint eid, int x,y,z, ubyte
            0x25 => {
                put_varint(&mut o, b.varint()?);
                pos_i(&mut o, b.pos()?);
                o.push(b.u8()?);
            }
            0x26 => return self.bulk(&mut b),
            // gq → ha: int, int x, ubyte y, int z, int data, bool
            0x28 => {
                let ef = b.i32()?;
                w32(&mut o, ef);
                pos_b(&mut o, b.pos()?);
                let mut data = b.i32()?;
                // 2001 블록 부서짐: 1.8 상태 id(id | meta<<12) = 1.7 id + (meta<<12) 와 같은 꼴 — 1.8 전용 블록만 바꾼다
                if ef == 2001 {
                    let st = block_down(((data & 4095) << 4 | (data >> 12) & 15) as u16) as i32;
                    data = (st >> 4) | (st & 15) << 12;
                }
                w32(&mut o, data);
                o.push(b.u8()?);
            }
            // gr → hb: 이름 문자열, float×7, int 수 (먼거리·인자 없음 → 이름에 붙임)
            0x2A => {
                let t = b.i32()?;
                let _long = b.bool()?;
                let floats = b.take(28)?;
                let count = b.i32()?;
                let Some(&(name, args)) = PARTICLES.get(t as usize) else { return Ok(vec![]) };
                let mut a = Vec::new();
                for _ in 0..args {
                    a.push(b.varint()?);
                }
                if name.is_empty() {
                    return Ok(vec![]);
                }
                let full = match name {
                    // 1.7 bma: iconcrack_<아이템>_<손상>
                    "iconcrack_" => format!("iconcrack_{}_{}", a.first().unwrap_or(&0), a.get(1).unwrap_or(&0)),
                    // blockcrack_<블록>_<meta> — 1.8 인자 = 상태 id (id | meta<<12)
                    "blockcrack_" | "blockdust_" => {
                        let s = a.first().copied().unwrap_or(0);
                        let st = block_down(((s & 4095) << 4 | (s >> 12) & 15) as u16);
                        format!("{name}{}_{}", st >> 4, st & 15)
                    }
                    n => n.to_string(),
                };
                put_string(&mut o, &full);
                o.extend_from_slice(floats);
                w32(&mut o, count);
            }
            // gc → gn: 종류 이름 → 번호, JSON 제목 → 맨 글자 + 「그대로」 bool
            0x2D => {
                let window = b.u8()?;
                let kind = b.string(32)?;
                let title = b.string(S)?;
                let slots = b.u8()?;
                let ty: u8 = match kind.as_str() {
                    "minecraft:chest" | "minecraft:container" => 0,
                    "minecraft:crafting_table" => 1,
                    "minecraft:furnace" => 2,
                    "minecraft:dispenser" => 3,
                    "minecraft:enchanting_table" => 4,
                    "minecraft:brewing_stand" => 5,
                    "minecraft:villager" => 6,
                    "minecraft:beacon" => 7,
                    "minecraft:anvil" => 8,
                    "minecraft:hopper" => 9,
                    "minecraft:dropper" => 10,
                    "EntityHorse" => 11,
                    _ => return Ok(vec![]),
                };
                self.windows.insert(window, ty);
                // 1.7 bjb.a(gn): 「그대로」가 아니면 제목을 번역 키로 본다. 1.8 {"translate":키} → (키, false)
                let (t, literal) = match serde_json::from_str::<serde_json::Value>(&title) {
                    Ok(serde_json::Value::Object(m)) if m.get("translate").is_some() && m.get("text").is_none() => (m["translate"].as_str().unwrap_or("").to_string(), false),
                    _ => (json_plain(&title), true),
                };
                o.push(window);
                o.push(ty);
                put_string(&mut o, &t.chars().take(32).collect::<String>());
                o.push(slots);
                o.push(literal as u8);
                if ty == 11 {
                    w32(&mut o, b.i32()?);
                }
            }
            // gf → gq: byte 창, short 칸, 1.7 슬롯
            0x2F => {
                o.push(b.u8()?);
                w16(&mut o, b.i16()?);
                slot18_to17(&mut b, &mut o)?;
            }
            // gd → go
            0x30 => {
                o.push(b.u8()?);
                let n = b.i16()?;
                w16(&mut o, n);
                for _ in 0..n.max(0) {
                    slot18_to17(&mut b, &mut o)?;
                }
            }
            // ge → gp 창 속성: 화로 번호가 다르다 (1.8 0 연료 남음 1 연료 전체 2 요리 3 요리 전체 / 1.7 0 요리 1 연료 남음 2 연료 전체),
            // 마법부여대 3~6(씨앗·힌트)·신호기 속성은 1.7 에 없다
            0x31 => {
                let w = b.u8()?;
                let p = b.i16()?;
                let v = b.i16()?;
                let p17 = match self.windows.get(&w) {
                    Some(2) => match p {
                        0 => 1,
                        1 => 2,
                        2 => 0,
                        _ => return Ok(vec![]),
                    },
                    Some(4) if p >= 3 => return Ok(vec![]),
                    Some(7) => return Ok(vec![]),
                    _ => p,
                };
                o.push(w);
                w16(&mut o, p17);
                w16(&mut o, v);
            }
            // hw → ii: int x, short y, int z, 맨 글자 4줄 (1.7 표지판 15자)
            0x33 => {
                pos_s(&mut o, b.pos()?);
                for _ in 0..4 {
                    let l = json_plain(&b.string(S)?);
                    put_string(&mut o, &l.chars().take(15).collect::<String>());
                }
            }
            0x34 => return self.map(&mut b),
            // ft → gf: int x, short y, int z, ubyte 행동, NBT gzip. 6 = 현수막은 1.7 에 없음
            0x35 => {
                pos_s(&mut o, b.pos()?);
                let act = b.u8()?;
                if act == 6 {
                    return Ok(vec![]);
                }
                o.push(act);
                if act == 5 {
                    // 화분: 1.8 Item = 문자열 이름 / 1.7 aqn(TileEntityFlowerPot).a(dh) = int id (dh.f("Item"))
                    let (tag, _) = crate::nbt::read_net(b.rest_peek())?;
                    let mut p = Vec::new();
                    let ob = match tag {
                        Some(mut t) => {
                            if let Some(crate::nbt::Tag::Str(n)) = t.get("Item").cloned() {
                                let id = crate::block::item_by_name(n.trim_start_matches("minecraft:")).map(|r| r.id).unwrap_or(0);
                                t.set("Item", crate::nbt::Tag::Int(id as i32));
                            }
                            crate::nbt::write(&t)
                        }
                        None => vec![0],
                    };
                    nbt18_to17(&mut Buf::new(&ob), &mut p)?;
                    o.extend_from_slice(&p);
                } else {
                    nbt18_to17(&mut b, &mut o)?;
                }
            }
            // gw → hj: int x,y,z
            0x36 => pos_i(&mut o, b.pos()?),
            // gz → ho: 이름 단위 (1.7 oi: 들어옴 (이름, true, 1000), 핑 (이름, true, 핑), 나감 (이름, false, 9999))
            0x38 => {
                let action = b.varint()?;
                let n = b.varint()?.max(0);
                let mut out = Vec::new();
                for _ in 0..n {
                    let uuid = u128::from_be_bytes(b.take(16)?.try_into().unwrap());
                    let entry = match action {
                        0 => {
                            let name = b.string(16)?;
                            let np = b.varint()?.max(0);
                            let mut props = Vec::new();
                            for _ in 0..np {
                                let k = b.string(S)?;
                                let v = b.string(S)?;
                                let sig = if b.bool()? { Some(b.string(S)?) } else { None };
                                props.push((k, v, sig));
                            }
                            let _gm = b.varint()?;
                            let ping = b.varint()?;
                            if b.bool()? {
                                b.string(S)?;
                            }
                            self.profiles.insert(uuid, (name.clone(), props));
                            Some((name, true, ping))
                        }
                        1 => {
                            b.varint()?;
                            None
                        }
                        2 => {
                            let ping = b.varint()?;
                            self.profiles.get(&uuid).map(|p| (p.0.clone(), true, ping))
                        }
                        3 => {
                            if b.bool()? {
                                b.string(S)?;
                            }
                            None
                        }
                        4 => self.profiles.remove(&uuid).map(|p| (p.0, false, 9999)),
                        _ => None,
                    };
                    if let Some((name, online, ping)) = entry {
                        let mut p = pkt(0x38);
                        put_string(&mut p, &name);
                        p.push(online as u8);
                        w16(&mut p, ping.clamp(-32768, 32767) as i16);
                        out.push(p);
                    }
                }
                return Ok(out);
            }
            // hq → ic: 이름, 표시, 모드 (렌더 종류 없음)
            0x3B => {
                let name = b.string(16)?;
                let mode = b.u8()?;
                let display = if mode == 0 || mode == 2 { b.string(32)? } else { String::new() };
                put_string(&mut o, &name);
                put_string(&mut o, &display);
                o.push(mode);
            }
            // hs → ie: 이름, 행동, (행동≠1 이면 목표, int 값)
            0x3C => {
                let name = b.string(40)?;
                let action = b.u8()?;
                let obj = b.string(16)?;
                put_string(&mut o, &name);
                o.push(action);
                if action != 1 {
                    put_string(&mut o, &obj);
                    w32(&mut o, b.varint()?);
                }
            }
            // hr → id: 이름표 보이기·색 없음, 선수 수 short
            0x3E => {
                let name = b.string(16)?;
                let mode = b.u8()?;
                put_string(&mut o, &name);
                o.push(mode);
                if mode == 0 || mode == 2 {
                    for _ in 0..3 {
                        put_string(&mut o, &b.string(S)?);
                    }
                    o.push(b.u8()?);
                    b.string(32)?;
                    b.u8()?;
                }
                if mode == 0 || mode == 3 || mode == 4 {
                    let n = b.varint()?.max(0);
                    w16(&mut o, n as i16);
                    for _ in 0..n {
                        put_string(&mut o, &b.string(40)?);
                    }
                }
            }
            // gg → gr: short 길이 바이트
            0x3F => {
                let ch = b.string(20)?;
                let d = b.rest();
                let data: Vec<u8> = match ch.as_str() {
                    // 1.7 oi: getServerModName().getBytes(UTF_8) 맨 바이트
                    "MC|Brand" => Buf::new(d).string(S)?.into_bytes(),
                    // 1.7 mw: int 창 + ago.a(et) (끝 사용·최대 사용 없음)
                    "MC|TrList" => {
                        let mut t = Buf::new(d);
                        let mut x = Vec::new();
                        w32(&mut x, t.i32()?);
                        let n = t.u8()?;
                        x.push(n);
                        for _ in 0..n {
                            slot18_to17(&mut t, &mut x)?;
                            slot18_to17(&mut t, &mut x)?;
                            let has = t.bool()?;
                            x.push(has as u8);
                            if has {
                                slot18_to17(&mut t, &mut x)?;
                            }
                            x.push(t.u8()?);
                            t.i32()?;
                            t.i32()?;
                        }
                        x
                    }
                    _ => d.to_vec(),
                };
                if data.len() > 32767 {
                    return Ok(vec![]);
                }
                put_string(&mut o, &ch);
                w16(&mut o, data.len() as i16);
                o.extend_from_slice(&data);
            }
            // gx 리소스팩 → 1.7 mw.a(String): S3F MC|RPack (URL 맨 바이트, 해시 없음)
            0x48 => {
                let url = b.string(S)?;
                let mut p = pkt(0x3F);
                put_string(&mut p, "MC|RPack");
                w16(&mut p, url.len() as i16);
                p.extend_from_slice(url.as_bytes());
                return Ok(vec![p]);
            }
            // 0x41 난이도 · 0x42 전투 · 0x43 카메라 · 0x44 월드보더 · 0x45 타이틀 · 0x46 압축 · 0x47 탭 머리 · 0x49 엔티티 NBT — 1.7 에 없음
            _ => return Ok(vec![]),
        }
        Ok(vec![o])
    }

    /// S1A·S1B·S0B·S11 이 숨긴 엔티티 것인지 (int / varint eid 가 맨 앞)
    fn hidden_first(&self, id: i32, body: &[u8]) -> bool {
        if self.hidden.is_empty() {
            return false;
        }
        match id {
            0x1A | 0x1B => body.len() >= 4 && self.hidden.contains(&i32::from_be_bytes(body[..4].try_into().unwrap())),
            _ => self.eid_hidden(body),
        }
    }

    /// DataWatcher 1.8 (pz) → 1.7 (te). 1.7 te.a(List) 는 모르는 번호는 무시하지만 같은 번호 다른 종류는 형변환 예외라,
    /// 1.8 전용 번호는 버리고 옮겨진 번호는 되돌린다 (docs/lanes/isrv-versions.md §5.2):
    /// - Entity 4(조용함)·종류 7(회전)은 1.7 에 없음 → 버림
    /// - 몹(EntityLiving): 이름표 2·3 → 10·11, 15(NoAI) 버림. 그 밖의 엔티티: 2·3 버림(1.7 에 이름표 없음)
    /// - EntityAgeable 12: byte → int
    /// - 엔더맨 16: short 상태 → 16 byte id + 17 byte meta
    /// - 액자(물체 71): 8·9 → 2·3
    /// - 수레(물체 10) 20: 상태 id → id | meta<<16
    /// - 사람 10(스킨 부분): 1.7 은 16 의 bit1 = 망토 숨김 (1.7 yz: 망토 보이기 설정이 16 의 2 비트)
    fn meta(&mut self, b: &mut Buf, o: &mut Vec<u8>, k: Kind) -> io::Result<()> {
        let living = matches!(k, Kind::Mob(_));
        loop {
            let h = b.u8()?;
            if h == 127 {
                break;
            }
            let ty = h >> 5;
            let idx = h & 31;
            // 값 읽기 (1.8 형식)
            let mut val = Vec::new();
            match ty {
                0 => val.push(b.u8()?),
                1 => val.extend_from_slice(b.take(2)?),
                2 | 3 => val.extend_from_slice(b.take(4)?),
                4 => put_string(&mut val, &b.string(S)?),
                5 => slot18_to17(b, &mut val)?,
                6 | 7 => val.extend_from_slice(b.take(12)?),
                _ => return Err(bad("1.8 메타데이터 종류")),
            }
            if ty == 7 || idx == 4 {
                continue;
            }
            let mut nidx = idx;
            if idx == 2 || idx == 3 {
                if living {
                    nidx += 8;
                } else {
                    continue;
                }
            }
            if living && idx == 15 {
                continue;
            }
            match k {
                Kind::Mob(m) if idx == 12 && ty == 0 && ageable(m) => {
                    o.push(2 << 5 | 12);
                    w32(o, val[0] as i8 as i32);
                    continue;
                }
                Kind::Mob(58) if idx == 16 && ty == 1 => {
                    // 1.8 상태 id = id | meta<<12
                    let raw = u16::from_be_bytes([val[0], val[1]]);
                    let st = block_down(((raw & 4095) << 4) | ((raw >> 12) & 15));
                    o.push(16);
                    o.push((st >> 4) as u8);
                    o.push(17);
                    o.push((st & 15) as u8);
                    continue;
                }
                Kind::Obj(71) if idx == 8 || idx == 9 => nidx = idx - 6,
                Kind::Obj(71) if idx == 2 || idx == 3 => continue,
                Kind::Obj(10) if idx == 20 && ty == 2 => {
                    let v = i32::from_be_bytes(val[..4].try_into().unwrap());
                    let st = block_down((((v & 4095) << 4) | ((v >> 12) & 15)) as u16) as i32;
                    o.push(2 << 5 | 20);
                    w32(o, (st >> 4) | (st & 15) << 16);
                    continue;
                }
                Kind::Player if idx == 10 => {
                    o.push(16);
                    o.push(if val[0] & 1 != 0 { 0 } else { 2 });
                    continue;
                }
                _ => {}
            }
            o.push(ty << 5 | nidx);
            o.extend_from_slice(&val);
        }
        o.push(127);
        Ok(())
    }

    /// go → gx: int, int, bool 통째, ushort 마스크, ushort Add 마스크, int 압축 길이, zlib(Deflater(-1))
    fn chunk(&mut self, b: &mut Buf) -> io::Result<Vec<Vec<u8>>> {
        let (cx, cz) = (b.i32()?, b.i32()?);
        let full = b.bool()?;
        let mask = b.u16()?;
        let n = b.varint()?.max(0) as usize;
        let d = b.take(n)?;
        let k = mask.count_ones() as usize;
        let sky = self.sky18(d.len(), k, full);
        // 내리기 (1.8 = 통째·마스크 0·빈 데이터): 1.7 은 new gx(청크, true, 0) — 섹션 없이 바이옴 256 만 (gx.a 의 var1 갈래)
        let (raw, add) = if full && mask == 0 && d.is_empty() { (vec![0u8; 256], 0) } else { column18_to17(d, mask, sky, full)? };
        let z = deflate(&raw);
        let mut o = pkt(0x21);
        w32(&mut o, cx);
        w32(&mut o, cz);
        o.push(full as u8);
        o.extend_from_slice(&mask.to_be_bytes());
        o.extend_from_slice(&add.to_be_bytes());
        w32(&mut o, z.len() as i32);
        o.extend_from_slice(&z);
        Ok(vec![o])
    }

    /// 1.8 열 데이터에 하늘빛이 있는지: 길이로 (모르면 차원 — 1.8 go 도 !provider.hasNoSky 로 정함)
    fn sky18(&self, len: usize, k: usize, full: bool) -> bool {
        let bio = if full { 256 } else { 0 };
        if len == k * 12288 + bio {
            true
        } else if len == k * 10240 + bio {
            false
        } else {
            self.dim == 0
        }
    }

    /// gp → gz: short 수, int 압축 길이, bool 하늘빛, zlib, (int, int, ushort 마스크, ushort Add)×n
    fn bulk(&mut self, b: &mut Buf) -> io::Result<Vec<Vec<u8>>> {
        let sky = b.bool()?;
        let cnt = b.varint()?.max(0) as usize;
        let mut metas = Vec::with_capacity(cnt);
        for _ in 0..cnt {
            metas.push((b.i32()?, b.i32()?, b.u16()?));
        }
        let mut raw = Vec::new();
        let mut adds = Vec::with_capacity(cnt);
        for &(_, _, mask) in &metas {
            let k = mask.count_ones() as usize;
            let len = k * (8192 + 2048 + if sky { 2048 } else { 0 }) + 256;
            let (r, add) = column18_to17(b.take(len)?, mask, sky, true)?;
            raw.extend_from_slice(&r);
            adds.push(add);
        }
        let z = deflate(&raw);
        let mut o = pkt(0x26);
        w16(&mut o, cnt as i16);
        w32(&mut o, z.len() as i32);
        o.push(sky as u8);
        o.extend_from_slice(&z);
        for (i, &(cx, cz, mask)) in metas.iter().enumerate() {
            w32(&mut o, cx);
            w32(&mut o, cz);
            o.extend_from_slice(&mask.to_be_bytes());
            o.extend_from_slice(&adds[i].to_be_bytes());
        }
        Ok(vec![o])
    }

    /// gu → he: 1.7 은 배율(2)·아이콘(1)·색 열(0, 열 하나씩)을 따로 (ayi.a(byte[]))
    fn map(&mut self, b: &mut Buf) -> io::Result<Vec<Vec<u8>>> {
        let id = b.varint()?;
        let scale = b.u8()?;
        let n = b.varint()?.max(0) as usize;
        let icons = b.take(n * 3)?;
        let cols = b.u8()?;
        let mut out = Vec::new();
        let one = |d: &[u8]| {
            let mut p = pkt(0x34);
            put_varint(&mut p, id);
            p.extend_from_slice(&(d.len() as u16).to_be_bytes());
            p.extend_from_slice(d);
            p
        };
        out.push(one(&[2, scale]));
        let mut ic = vec![1u8];
        ic.extend_from_slice(icons);
        out.push(one(&ic));
        if cols > 0 {
            let rows = b.u8()? as usize;
            let (x0, y0) = (b.u8()?, b.u8()?);
            let len = b.varint()?.max(0) as usize;
            let data = b.take(len)?;
            for c in 0..cols as usize {
                let mut d = vec![0u8, x0.wrapping_add(c as u8), y0];
                for r in 0..rows {
                    d.push(*data.get(c + r * cols as usize).unwrap_or(&0));
                }
                out.push(one(&d));
            }
        }
        Ok(out)
    }
}

/// java.util.zip.Deflater(-1) = zlib 기본 압축 (6)
fn deflate(raw: &[u8]) -> Vec<u8> {
    let mut z = flate2::write::ZlibEncoder::new(Vec::with_capacity(raw.len() / 4), flate2::Compression::default());
    let _ = z.write_all(raw);
    z.finish().unwrap_or_default()
}

/// 1.8 열 데이터 (섹션마다 u16 LE id<<4|meta ×4096 → 블록빛 → (하늘빛) → (바이옴))
/// → 1.7 (gx.a 순서: 모든 섹션 Blocks → 모든 Meta → 블록빛 → (하늘빛) → Add(마스크 섹션) → (바이옴)), Add 마스크
pub fn column18_to17(d: &[u8], mask: u16, sky: bool, full: bool) -> io::Result<(Vec<u8>, u16)> {
    let k = mask.count_ones() as usize;
    let need = k * (8192 + 2048 + if sky { 2048 } else { 0 }) + if full { 256 } else { 0 };
    if d.len() < need {
        return Err(bad("1.8 청크 데이터 짧음"));
    }
    let mut blocks = vec![0u8; k * 4096];
    let mut metas = vec![0u8; k * 2048];
    let mut adds: Vec<Vec<u8>> = Vec::new();
    let mut add_mask = 0u16;
    let ys: Vec<usize> = (0..16).filter(|y| mask & (1 << y) != 0).collect();
    for (si, &y) in ys.iter().enumerate() {
        let src = &d[si * 8192..si * 8192 + 8192];
        let mut add = vec![0u8; 2048];
        let mut any = false;
        for i in 0..4096 {
            let st = block_down(u16::from_le_bytes([src[i * 2], src[i * 2 + 1]]));
            let id = st >> 4;
            blocks[si * 4096 + i] = id as u8;
            let m = (st & 15) as u8;
            metas[si * 2048 + (i >> 1)] |= m << ((i & 1) * 4);
            let hi = ((id >> 8) & 15) as u8;
            if hi != 0 {
                any = true;
                add[i >> 1] |= hi << ((i & 1) * 4);
            }
        }
        if any {
            add_mask |= 1 << y;
            adds.push(add);
        }
    }
    let mut o = Vec::with_capacity(need + adds.len() * 2048);
    o.extend_from_slice(&blocks);
    o.extend_from_slice(&metas);
    let p = k * 8192;
    let light_len = k * 2048 + if sky { k * 2048 } else { 0 };
    o.extend_from_slice(&d[p..p + light_len]);
    for a in &adds {
        o.extend_from_slice(a);
    }
    if full {
        o.extend_from_slice(&d[p + light_len..p + light_len + 256]);
    }
    Ok((o, add_mask))
}

/// 1.8.9 EnumParticleTypes 번호 → (1.7.10 bma 이름, 1.8 인자 수). 이름 빈칸 = 1.7 에 없음(장벽·물방울·줍기·엘더 가디언 출현)
pub const PARTICLES: [(&str, u8); 42] = [
    ("explode", 0),
    ("largeexplode", 0),
    ("hugeexplosion", 0),
    ("fireworksSpark", 0),
    ("bubble", 0),
    ("splash", 0),
    ("wake", 0),
    ("suspended", 0),
    ("depthsuspend", 0),
    ("crit", 0),
    ("magicCrit", 0),
    ("smoke", 0),
    ("largesmoke", 0),
    ("spell", 0),
    ("instantSpell", 0),
    ("mobSpell", 0),
    ("mobSpellAmbient", 0),
    ("witchMagic", 0),
    ("dripWater", 0),
    ("dripLava", 0),
    ("angryVillager", 0),
    ("happyVillager", 0),
    ("townaura", 0),
    ("note", 0),
    ("portal", 0),
    ("enchantmenttable", 0),
    ("flame", 0),
    ("lava", 0),
    ("footstep", 0),
    ("cloud", 0),
    ("reddust", 0),
    ("snowballpoof", 0),
    ("snowshovel", 0),
    ("slime", 0),
    ("heart", 0),
    ("", 0),
    ("iconcrack_", 2),
    ("blockcrack_", 1),
    ("blockdust_", 1),
    ("", 0),
    ("", 0),
    ("", 0),
];

// ───────────────────────── 받기: 1.7 → 1.8 ─────────────────────────

/// 1.7.10 C→S 패킷(id 포함) → 같은 뜻의 1.8.9 패킷(id 포함). None = 1.8 서버에 넘길 것 없음.
pub fn up(p17: &[u8]) -> io::Result<Option<Vec<u8>>> {
    let mut b = Buf::new(p17);
    let id = b.varint()?;
    let body = &p17[b.p..];
    let mut o = pkt(id);
    match id {
        // jc int → varint
        0x00 => put_varint(&mut o, b.i32()?),
        // ir 채팅, iy/iv(03 05) 같은 형식, jh(09) short, iw(0D), jl(0F), jg(11), jl(13) 같은 형식
        0x01 | 0x03 | 0x05 | 0x09 | 0x0D | 0x0F | 0x11 | 0x13 => o.extend_from_slice(body),
        // ja: int 대상, byte 행동 → varint, varint (0 상호작용 1 공격 — 번호 같음)
        0x02 => {
            put_varint(&mut o, b.i32()?);
            put_varint(&mut o, b.i8()? as i32);
        }
        // je/jf: x, minY, stance(눈), z → x, y(= minY), z, 나머지 … 그리고 맨 뒤에 f64 (stance − minY).
        // 1.8 본문에는 없는 꼬리 — server.rs 가 1.7 일 때만 읽어 nh.a(je) 의 Illegal stance 검사에 쓴다.
        // nh: d()·f() 가 둘 다 −999 면 j()=false (자리 없음) → 검사 안 함 → 꼬리 NaN
        0x04 | 0x06 => {
            let x = b.f64()?;
            let y = b.f64()?;
            let stance = b.f64()?;
            let z = b.f64()?;
            for v in [x, y, z] {
                o.extend_from_slice(&v.to_be_bytes());
            }
            o.extend_from_slice(b.rest());
            let d = if y == -999.0 && stance == -999.0 { f64::NAN } else { stance - y };
            o.extend_from_slice(&d.to_be_bytes());
        }
        // ji: byte 상태, int x, ubyte y, int z, byte 면 → byte, BlockPos, byte
        0x07 => {
            o.push(b.u8()?);
            let (x, y, z) = (b.i32()?, b.u8()? as i32, b.i32()?);
            o.extend_from_slice(&pack_pos(x, y, z).to_be_bytes());
            o.push(b.u8()?);
        }
        // jo: int x, ubyte y, int z, byte 면, 1.7 슬롯, byte×3 → BlockPos … 1.8 슬롯.
        // 블록 없이 쓰기(면 255)는 1.7 이 (-1, 255, -1) — 1.8 은 (-1, -1, -1)
        0x08 => {
            let (x, y, z) = (b.i32()?, b.u8()? as i32, b.i32()?);
            let face = b.u8()?;
            let y = if face == 255 && y == 255 { -1 } else { y };
            o.extend_from_slice(&pack_pos(x, y, z).to_be_bytes());
            o.push(face);
            slot17_to18(&mut b, &mut o)?;
            o.extend_from_slice(b.take(3)?);
        }
        // ip: int 엔티티, byte 동작 — 1.7 nh.a(ip): 동작 1 만 휘두르기. 1.8 C0A 는 빈 패킷
        0x0A => {
            let _e = b.i32()?;
            if b.i8()? != 1 {
                return Ok(None);
            }
        }
        // jj: int eid, byte 행동(1부터), int → varint, varint(행동−1), varint
        0x0B => {
            put_varint(&mut o, b.i32()?);
            put_varint(&mut o, b.i8()? as i32 - 1);
            put_varint(&mut o, b.i32()?);
        }
        // jk: float, float, bool 점프, bool 내림 → 깃발 byte
        0x0C => {
            o.extend_from_slice(b.take(8)?);
            let jump = b.bool()?;
            let unmount = b.bool()?;
            o.push(jump as u8 | (unmount as u8) << 1);
        }
        // ix: byte, short, byte, short, byte, 1.7 슬롯
        0x0E => {
            o.extend_from_slice(b.take(1 + 2 + 1 + 2 + 1)?);
            slot17_to18(&mut b, &mut o)?;
        }
        // jm: short, 1.7 슬롯
        0x10 => {
            o.extend_from_slice(b.take(2)?);
            slot17_to18(&mut b, &mut o)?;
        }
        // jn: int x, short y, int z, String(15)×4 맨 글자 → BlockPos, 채팅 JSON ×4 (1.8 클라가 보내는 꼴 = JSON 문자열)
        0x12 => {
            let (x, y, z) = (b.i32()?, b.i16()? as i32, b.i32()?);
            o.extend_from_slice(&pack_pos(x, y, z).to_be_bytes());
            for _ in 0..4 {
                put_string(&mut o, &json_string(&b.string(15)?));
            }
        }
        // iq: 글자만 → 1.8 은 끝에 「겨눈 블록 있음」 bool
        0x14 => {
            put_string(&mut o, &b.string(S)?);
            o.push(0);
        }
        // iu: 언어, 시야, 채팅, 색, 난이도 byte, 망토 bool → 1.8: …, 스킨 부분 (망토 비트 + 나머지 켬)
        0x15 => {
            put_string(&mut o, &b.string(7)?);
            o.push(b.u8()?);
            o.push(b.u8()?);
            o.push(b.u8()?);
            let _difficulty = b.u8()?;
            let cape = b.bool()?;
            o.push(0x7e | cape as u8);
        }
        // is: byte → varint
        0x16 => put_varint(&mut o, b.i8()? as i32),
        // iz: String 채널, short 길이, 바이트
        0x17 => {
            let ch = b.string(20)?;
            let n = b.i16()?.max(0) as usize;
            let d = b.take(n)?;
            put_string(&mut o, &ch);
            match ch.as_str() {
                // 맨 바이트 → 1.8 PacketBuffer 문자열
                "MC|Brand" | "MC|ItemName" => put_string(&mut o, &String::from_utf8_lossy(d)),
                "MC|BEdit" | "MC|BSign" => slot17_to18(&mut Buf::new(d), &mut o)?,
                // nh: byte 종류, (0: int xyz / 1: int 엔티티), 문자열 → 1.8 은 끝에 trackOutput (1.7 은 늘 추적 = true)
                "MC|AdvCdm" => {
                    let mut t = Buf::new(d);
                    let mode = t.u8()?;
                    o.push(mode);
                    o.extend_from_slice(t.take(if mode == 0 { 12 } else { 4 })?);
                    put_string(&mut o, &t.string(S)?);
                    o.push(1);
                }
                _ => o.extend_from_slice(d),
            }
        }
        _ => return Ok(None),
    }
    Ok(Some(o))
}

// ───────────────────────── 로그인 ─────────────────────────

/// S01 암호화 요청 1.7 jt: String 서버 id, short 길이 공개키, short 길이 토큰
pub fn login_enc_req(server_id: &str, key: &[u8], token: &[u8]) -> Vec<u8> {
    let mut o = pkt(0x01);
    put_string(&mut o, server_id);
    w16(&mut o, key.len() as i16);
    o.extend_from_slice(key);
    w16(&mut o, token.len() as i16);
    o.extend_from_slice(token);
    o
}

/// C01 암호화 응답 1.7 jx (id 뒤 본문): short 길이 공유키, short 길이 토큰
pub fn login_enc_resp(b: &mut Buf) -> io::Result<(Vec<u8>, Vec<u8>)> {
    let n = b.i16()?.max(0) as usize;
    let s = b.take(n)?.to_vec();
    let n = b.i16()?.max(0) as usize;
    let t = b.take(n)?.to_vec();
    Ok((s, t))
}
