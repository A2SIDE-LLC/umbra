//! 와이어 사슬: isrv 게임 코드의 1.8.9 본문 → (v1122::wire::S2c) → 1.12.2 본문 → (여기 S2c) → 1.16.5(754) 본문.
//! 받기는 그 반대: 1.16.5 → (여기 C2s) → 1.12.2 → (v1122::wire::C2s) → 1.8.9. 버전 사슬 설계 docs/lanes/isrv-versions.md §2.1.
//! 1.12 → 1.16 차이 지도: docs/lanes/isrv-v1165.md (번호표 = 클라 레인 docs/lanes/v1165.md §1·§9 를 거꾸로, 패킷 꼴은 정품 1.16.5 클래스 대조).
//! 1.8 본문에서 바로 1.16 으로 가는 것: 로그인 성공(UUID int4)·JoinGame(코덱)·Respawn·청크(빛 분리)·블록 바꿈 (1.12 를 거치면 평탄화 번호를 두 번 옮기게 됨).

use super::meta::{self, pos14, K16};
use super::{chunk, item, tables};
use crate::proto::{put_varint, Buf, Out};
use std::collections::{HashMap, VecDeque};
use std::io;
use std::sync::{Arc, Mutex};

/// 보내기·받기 스레드가 같이 보는 것 (탭 완성 번호, 플레이어 청크 = 1.14+ 시야 가운데)
#[derive(Default)]
pub struct Shared {
    /// (거래 번호, 물어본 글)
    tab: VecDeque<(i32, String)>,
    /// 클라가 보낸 마지막 자리 (x, y, z)
    pos: Option<(f64, f64, f64)>,
}

/// ---- s1165b ---- 이미 1.16.5 형식인 본문을 감싸는 isrv 전용 번호 (v1122 RAW12 = 0xF0 와 같은 꼴). 1.16.5 서버에서만 보낼 것 —
/// 1.8.9 연결엔 번역기가 없어 그대로 나간다
pub const RAW16: i32 = 0xF1;

pub fn raw16(o: Out) -> Out {
    let mut w = Out::id(RAW16);
    w.bytes(&o.0);
    w
}

pub fn pair() -> crate::ver::Wire {
    let sh = Arc::new(Mutex::new(Shared::default()));
    (Box::new(S2c::new(sh.clone())), Box::new(C2s::new(sh)))
}

/// 서버 시야 (Login 의 view distance — 1.16 클라 청크 저장소 반지름 = max(2, 이 값) + 3). 서버가 띄울 때 넣는다
static VIEW: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(10);
pub fn set_view(v: i32) {
    VIEW.store(v.clamp(2, 32), std::sync::atomic::Ordering::Relaxed);
}

const TAGS: &[u8] = include_bytes!("../../../../data/tags1165.bin");

fn unpos18(v: i64) -> (i32, i32, i32) {
    ((v >> 38) as i32, ((v << 26) >> 52) as i32, ((v << 38) >> 38) as i32)
}

fn pos18_to14(b: &mut Buf) -> io::Result<i64> {
    let (x, y, z) = unpos18(b.i64()?);
    Ok(pos14(x, y, z))
}

fn unpos14(v: i64) -> (i32, i32, i32) {
    ((v >> 38) as i32, ((v << 52) >> 52) as i32, ((v << 26) >> 38) as i32)
}

fn uuid(b: &mut Buf) -> io::Result<u128> {
    Ok(((b.i64()? as u64 as u128) << 64) | b.i64()? as u64 as u128)
}

/// 1.8 「대시 있는 UUID」 → u128
fn parse_uuid(s: &str) -> u128 {
    u128::from_str_radix(&s.replace('-', ""), 16).unwrap_or(0)
}

/// 엔티티 번호로 만든 UUID (v1122::wire 와 같은 꼴)
fn ent_uuid(eid: i32) -> u128 {
    (0x6d63_3138_3972_4000u128 << 64) | (0x8000_0000_0000_0000u64 | eid as u32 as u64) as u128
}

/// 서버 → 클라
pub struct S2c {
    inner: crate::v1122::wire::S2c,
    sh: Arc<Mutex<Shared>>,
    play: bool,
    sky: bool,
    kinds: HashMap<i32, K16>,
    /// 마지막으로 알린 시야 가운데 (섹션 x, y, z — 정품은 섹션이 바뀌면 보냄)
    center: Option<(i32, i32, i32)>,
    /// 마지막 S08 자리 (상대 깃발 계산용)
    last: (f64, f64, f64),
    /// ---- s1165b ---- 해골·현수막 자리 → 1.8 상태 (chunk::is_special)
    special: HashMap<(i32, i32, i32), u16>,
    /// ---- raid1165 ---- 생겼고 아직 메타를 안 보낸 엔티티 (처음 메타에 기본 칸 채우기)
    fresh: std::collections::HashSet<i32>,
    /// ---- bug19 ---- 내 eid (S01 Login) — 리스폰 때 엔티티 종류 표를 비워도 남긴다
    me: Option<i32>,
    /// ---- s1165b ---- 접속 묶음을 정품 순서로 (Login 부터 첫 청크까지 잡아 둠, None = 안 잡음)
    held: Option<(std::time::Instant, Vec<Vec<u8>>)>,
}

/// ---- s1165b ---- 정품 1.16.5 접속 순서 (acu PlayerList.a(nd, aah) placeNewPlayer → zs.a(aah, true) → acu.a(aah, aag) sendLevelInfo →
/// aah.u() …, s1165b 봇 대조로 확인): 청크 앞 묶음은 Login 0x24 · 상표 0x17 · 난이도 0x0D · 능력 0x30 · 든 칸 0x3F · 조합법 0x5A · 태그 0x5B ·
/// 권한 0x1A · 명령 0x10 · 조합책 0x35 · 위치 0x34 · 목록 0x32 · 시야 가운데 0x40, 청크 뒤 묶음은 경계 0x3D · 시간 0x4E · 스폰 0x42 · 창 0x13 ·
/// 칸 0x15 · 체력 0x49 · 경험치 0x48 · 킵얼라이브 0x1F · 메타 0x44 · 속성 0x58 · 발전 과제 0x57. 그 밖은 청크 뒤 묶음 끝 (받은 차례대로)
fn join_rank(id: u8) -> (bool, u8) {
    const PRE: [u8; 13] = [0x24, 0x17, 0x0D, 0x30, 0x3F, 0x5A, 0x5B, 0x1A, 0x10, 0x35, 0x34, 0x32, 0x40];
    const POST: [u8; 11] = [0x3D, 0x4E, 0x42, 0x13, 0x15, 0x49, 0x48, 0x1F, 0x44, 0x58, 0x57];
    if let Some(i) = PRE.iter().position(|&x| x == id) {
        return (true, i as u8);
    }
    (false, POST.iter().position(|&x| x == id).unwrap_or(POST.len()) as u8)
}

impl S2c {
    pub fn new(sh: Arc<Mutex<Shared>>) -> S2c {
        S2c { inner: crate::v1122::wire::S2c::new(), sh, play: false, sky: true, kinds: HashMap::new(), center: None, last: (0.0, 0.0, 0.0), special: HashMap::new(), held: None, fresh: Default::default(), me: None }
    }

    #[cfg(test)]
    pub fn playing() -> S2c {
        let mut t = S2c::new(Arc::default());
        let mut o = Out::id(0x02);
        o.string("00000000-0000-0000-0000-000000000001").string("t");
        t.out(&o.0);
        t
    }

    pub fn out(&mut self, body: &[u8]) -> Vec<Vec<u8>> {
        let id = body.first().copied().unwrap_or(0);
        match self.out_inner(body) {
            Ok(mut v) => {
                if self.play {
                    // 서버 순간이동(S08 → 0x34) 뒤에는 위치 다음에, 클라 이동으로 바뀐 것은 다음 패킷 앞에
                    self.center_check(&mut v, id == 0x08);
                }
                if id == 0x01 && self.play {
                    self.held = Some((std::time::Instant::now(), Vec::new()));
                }
                self.hold(v)
            }
            Err(e) => {
                eprintln!("[isrv/1.16.5] 보내는 패킷 0x{id:02X} 고쳐 쓰기 실패: {e}");
                Vec::new()
            }
        }
    }

    /// ---- s1165b ---- 접속 묶음 잡기: 첫 청크(0x20)가 나오면 [청크 앞 묶음(정품 차례)] + 청크 + [청크 뒤 묶음] 으로 내보낸다.
    /// 청크가 1.5 초 안에 안 오면(모드가 청크를 잡는 등) 그때까지 모은 것을 같은 차례로 내보냄
    fn hold(&mut self, mut v: Vec<Vec<u8>>) -> Vec<Vec<u8>> {
        let Some((t0, buf)) = self.held.as_mut() else { return v };
        let chunky = v.iter().any(|p| p.first() == Some(&0x20));
        if !chunky {
            buf.extend(std::mem::take(&mut v));
            if t0.elapsed().as_millis() < 1500 && buf.len() < 512 {
                return Vec::new();
            }
        }
        let (_, buf) = self.held.take().unwrap();
        let (mut pre, mut post): (Vec<_>, Vec<_>) = buf.into_iter().partition(|p| join_rank(p[0]).0);
        pre.sort_by_key(|p| join_rank(p[0]).1);
        post.sort_by_key(|p| join_rank(p[0]).1);
        let mut out = pre;
        if chunky {
            out.extend(v);
        }
        out.extend(post);
        out
    }

    /// 클라 자리가 다른 섹션으로 넘어갔으면 SetChunkCacheCenter(0x40, 청크 x·z). 정품 zs ChunkMap.a(aah) move:
    /// `if (옛 섹션.s() != 새 섹션.s() …) c(aah)` → `new qw(청크 x, 청크 z)` — 섹션(asLong)이라 **y 만 바뀌어도** 다시 보낸다
    fn center_check(&mut self, v: &mut Vec<Vec<u8>>, after: bool) {
        let p = self.sh.lock().unwrap_or_else(|e| e.into_inner()).pos;
        if let Some((x, y, z)) = p {
            let c = ((x.floor() as i32) >> 4, (y.floor() as i32) >> 4, (z.floor() as i32) >> 4);
            if self.center != Some(c) {
                self.center = Some(c);
                let mut o = Out::id(0x40);
                o.varint(c.0).varint(c.2);
                if after {
                    v.push(o.0);
                } else {
                    v.insert(0, o.0);
                }
            }
        }
    }

    fn out_inner(&mut self, body: &[u8]) -> io::Result<Vec<Vec<u8>>> {
        let mut b = Buf::new(body);
        let id = b.varint()?;
        if !self.play {
            // 로그인 단계: S02 성공(1.8 대시 UUID 글) → 1.16 ua (UUID int4 = 16바이트, 이름)
            if id == 0x02 {
                self.inner.out(body);
                self.play = true;
                let u = parse_uuid(&b.string(36)?);
                let name = b.string(16)?;
                let mut o = Out::id(0x02);
                o.uuid(u).string(&name);
                return Ok(vec![o.0]);
            }
            return Ok(vec![body.to_vec()]);
        }
        match id {
            0x01 => {
                self.inner.out(body);
                self.kinds.clear();
                return self.join(&mut b);
            }
            // ---- isdpack ---- 서버 속 표식 S3F "isrv:tags16" + 태그 본문 → 1.16 rd 태그 (/reload·/datapack 뒤 PlayerList.t)
            0x3F => {
                let mut c = Buf::new(body);
                c.varint()?;
                let ch = c.string(64).ok();
                if ch.as_deref() == Some(crate::datapack::TAGS_CHANNEL) {
                    let mut t = Out::id(0x5B);
                    t.bytes(c.rest());
                    return Ok(vec![t.0]);
                }
                // ---- isflat ---- 서버 속 표식 S3F "isrv:raw16" + 1.16 패킷 통째 (DeclareRecipes 등)
                if ch.as_deref() == Some(crate::flat::RAW16_CHANNEL) {
                    return Ok(vec![c.rest().to_vec()]);
                }
            }
            0x07 => {
                self.inner.out(body);
                self.kinds.clear();
                // ---- bug19 ---- 내 몸은 표에서 빼지 않는다: 빼면 리스폰 뒤 내 eid 의 메타(S1C → 1.16 ra)가 kind_of 에서 버려져
                // 깃발(겉날개·웅크림·불)·공기가 다시 접속할 때까지 안 갔다. 정품은 리스폰 뒤 새 몸 값을 보낸다 (1.16 aaf packDirty → ra, 중계 기록)
                if let Some(me) = self.me {
                    self.kinds.insert(me, K16::Player);
                }
                return self.respawn(&mut b);
            }
            0x08 => {
                let (x, y, z) = (b.f64()?, b.f64()?, b.f64()?);
                b.f32()?;
                b.f32()?;
                let f = b.u8()?;
                let nx = if f & 1 != 0 { self.last.0 + x } else { x };
                let ny = if f & 2 != 0 { self.last.1 + y } else { y };
                let nz = if f & 4 != 0 { self.last.2 + z } else { z };
                self.last = (nx, ny, nz);
                self.sh.lock().unwrap_or_else(|e| e.into_inner()).pos = Some((nx, ny, nz));
            }
            RAW16 => return Ok(vec![b.rest().to_vec()]),
            0x21 => {
                let mut sp = Vec::new();
                let mut c = Buf::new(body);
                c.varint()?;
                let (cx, cz) = (c.i32()?, c.i32()?);
                let full = c.bool()?;
                if full {
                    // 통째 청크(또는 내림): 그 청크의 기억을 비우고 새로
                    self.special.retain(|&(x, _, z), _| (x >> 4, z >> 4) != (cx, cz));
                }
                let v = chunk::s21(&mut b, self.sky, &mut sp)?;
                self.special.extend(sp);
                return Ok(v);
            }
            0x26 => {
                let mut sp = Vec::new();
                let v = chunk::s26(&mut b, &mut sp)?;
                self.special.extend(sp);
                return Ok(v);
            }
            0x23 => {
                let (x, y, z) = b.pos()?;
                let st = b.varint()?;
                self.remember(x, y, z, if st < 0x10000 { st as u16 } else { 0 }); // isflat 보존 칸(0x10000+)은 해골·현수막 아님
                let mut o = Out::id(0x0B);
                // ---- gui1165 ---- 문 위칸 = 아래칸 facing·open (chunk::door_upper). 아래칸이 바뀌면(열기·닫기) 기억한 위칸도 다시 보낸다
                let raw = if st < 0x10000 { st as u16 } else { 0 };
                let below = self.special.get(&(x, y - 1, z)).copied().unwrap_or(0);
                let s16 = chunk::door_upper(raw, below).unwrap_or_else(|| crate::flat::wire16(st));
                o.i64(pos14(x, y, z)).varint(s16 as i32);
                let mut v = vec![o.0];
                if chunk::is_door(raw) && raw & 8 == 0 {
                    if let Some(up) = self.special.get(&(x, y + 1, z)).copied().and_then(|u| chunk::door_upper(u, raw)) {
                        let mut o = Out::id(0x0B);
                        o.i64(pos14(x, y + 1, z)).varint(up as i32);
                        v.push(o.0);
                    }
                }
                return Ok(v);
            }
            0x22 => {
                return multi_block(&mut b, &mut self.special);
            }
            _ => {}
        }
        let mut out = Vec::new();
        for p in self.inner.out(body) {
            match self.t12(&p) {
                Ok(v) => out.extend(v),
                Err(e) => eprintln!("[isrv/1.16.5] 1.12 패킷 0x{:02X} → 1.16 실패: {e}", p.first().copied().unwrap_or(0)),
            }
        }
        Ok(out)
    }

    /// 1.8 S01 → 1.16 px Login (+ 태그 rx·명령 트리 pd — 정품 PlayerList.placeNewPlayer 순서: 로그인·상표·난이도·능력·들고 있는 칸·조합법·태그·상태·명령)
    fn join(&mut self, b: &mut Buf) -> io::Result<Vec<Vec<u8>>> {
        let eid = b.i32()?;
        let mode = b.u8()?;
        let dim = b.i8()? as i32;
        let _diff = b.u8()?;
        let max = b.u8()?;
        let lt = b.string(16)?;
        let reduced = b.bool()?;
        let (world, sky) = tables::world_of(dim);
        self.sky = sky;
        self.kinds.insert(eid, K16::Player);
        self.me = Some(eid);
        let mut o = Out::id(0x24);
        o.i32(eid).bool(mode & 8 != 0).u8(mode & 7).i8(-1).varint(3);
        for w in ["minecraft:overworld", "minecraft:the_nether", "minecraft:the_end"] {
            o.string(w);
        }
        o.bytes(tables::CODEC).bytes(&tables::dim_element(world)).string(world).i64(0).varint(max as i32);
        o.varint(VIEW.load(std::sync::atomic::Ordering::Relaxed)).bool(reduced).bool(true).bool(false).bool(lt.eq_ignore_ascii_case("flat"));
        let mut t = Out::id(0x5B);
        // ---- isdpack ---- 데이터팩 태그(vanilla + 켠 팩)를 읽었으면 그것, 아니면 정품 vanilla 그대로
        match crate::datapack::tags_packet16() {
            Some(p) => t.bytes(&p),
            None => t.bytes(TAGS),
        };
        // ---- iscmd2 ---- 명령 나무 pd 는 서버가 권한별로 보낸다 (cmd13::declare::send_perm)
        Ok(vec![o.0, t.0])
    }

    /// 1.8 S07 → 1.16 qp Respawn
    fn respawn(&mut self, b: &mut Buf) -> io::Result<Vec<Vec<u8>>> {
        let dim = b.i32()?;
        let _diff = b.u8()?;
        let mode = b.u8()?;
        let lt = b.string(16)?;
        let (world, sky) = tables::world_of(dim);
        self.sky = sky;
        self.center = None;
        let mut o = Out::id(0x39);
        o.bytes(&tables::dim_element(world)).string(world).i64(0).u8(mode & 7).u8(255).bool(false).bool(lt.eq_ignore_ascii_case("flat")).bool(false);
        Ok(vec![o.0])
    }

    fn remember(&mut self, x: i32, y: i32, z: i32, st: u16) {
        remember(&mut self.special, x, y, z, st)
    }

    fn kind_of(&self, eid: i32) -> Option<K16> {
        self.kinds.get(&eid).copied()
    }

    fn meta_pkt(&mut self, eid: i32, k: K16, b: &mut Buf) -> io::Result<Option<Vec<u8>>> {
        let m = meta::read12(b)?;
        let first = self.fresh.remove(&eid);
        Ok(meta::convert_at(k, &m, first).map(|v| {
            let mut o = Out::id(0x44);
            o.varint(eid).bytes(&v);
            o.0
        }))
    }

    /// 1.12 본문 하나 → 1.16 본문 0..n
    fn t12(&mut self, body: &[u8]) -> io::Result<Vec<Vec<u8>>> {
        let mut b = Buf::new(body);
        let id = b.varint()?;
        if let Some(n) = same12(id) {
            if id == 0x32 {
                let mut c = Buf::new(body);
                c.varint()?;
                for _ in 0..c.varint()? {
                    let e = c.varint()?;
                    self.kinds.remove(&e);
                }
            }
            let mut o = Out::id(n);
            o.bytes(b.rest());
            return Ok(vec![o.0]);
        }
        let one = |o: Out| -> io::Result<Vec<Vec<u8>>> { Ok(vec![o.0]) };
        match id {
            // hx SpawnObject → on AddEntity (종류 = 1.16 레지스트리, data 뜻 dwu.a(on)) · 갑옷 거치대는 살아있는 것이라 op AddMob
            0x00 => {
                let eid = b.varint()?;
                let u = uuid(&mut b)?;
                let t = b.u8()?;
                let (x, y, z) = (b.f64()?, b.f64()?, b.f64()?);
                let (pitch, yaw) = (b.i8()?, b.i8()?);
                let data = b.i32()?;
                let (vx, vy, vz) = (b.i16()?, b.i16()?, b.i16()?);
                let Some(name) = tables::obj_name16(t, data) else { return Ok(vec![]) };
                let Some(ty) = tables::ent16(name) else { return Ok(vec![]) };
                if name == "armor_stand" {
                    self.kinds.insert(eid, K16::ArmorStand);
                    let mut o = Out::id(0x02);
                    o.varint(eid).uuid(u).varint(ty).f64(x).f64(y).f64(z).i8(yaw).i8(pitch).i8(yaw).i16(0).i16(0).i16(0);
                    return one(o);
                }
                self.kinds.insert(eid, K16::Obj(name));
                self.fresh.insert(eid);
                let data16 = match name {
                    "falling_block" => tables::state16_of_12(data) as i32,
                    // 1.12 가로 순번(남0 서1 북2 동3) → 1.16 3D 방향(아래0 위1 북2 남3 서4 동5)
                    "item_frame" => match data {
                        1 => 4,
                        2 => 2,
                        3 => 5,
                        _ => 3,
                    },
                    // 1.12 = 쏜 엔티티 + 1, 1.16 = 쏜 엔티티 (없으면 자기 번호 — AbstractArrow.getAddEntityPacket)
                    "arrow" | "spectral_arrow" | "trident" => if data > 0 { data - 1 } else { eid },
                    n if n.ends_with("minecart") => 0,
                    _ => data,
                };
                let mut o = Out::id(0x00);
                o.varint(eid).uuid(u).varint(ty).f64(x).f64(y).f64(z).i8(pitch).i8(yaw).i32(data16).i16(vx).i16(vy).i16(vz);
                one(o)
            }
            // hz SpawnGlobalEntity(번개) → on AddEntity lightning_bolt
            0x02 => {
                let eid = b.varint()?;
                b.u8()?;
                let (x, y, z) = (b.f64()?, b.f64()?, b.f64()?);
                let Some(ty) = tables::ent16("lightning_bolt") else { return Ok(vec![]) };
                let mut o = Out::id(0x00);
                o.varint(eid).uuid(ent_uuid(eid)).varint(ty).f64(x).f64(y).f64(z).i8(0).i8(0).i32(0).i16(0).i16(0).i16(0);
                one(o)
            }
            // ia SpawnMob → op AddMob (1.15 부터 메타 없음) + ra SetEntityData
            0x03 => {
                let eid = b.varint()?;
                let u = uuid(&mut b)?;
                let t = b.varint()?;
                let rest = b.take(24 + 3 + 6)?.to_vec();
                let Some(ty) = tables::ent16_of12(t) else { return Ok(vec![]) };
                let k = K16::Mob(t);
                self.kinds.insert(eid, k);
                self.fresh.insert(eid);
                let mut o = Out::id(0x02);
                o.varint(eid).uuid(u).varint(ty).bytes(&rest);
                let mut v = vec![o.0];
                v.extend(self.meta_pkt(eid, k, &mut b)?);
                Ok(v)
            }
            // ib Painting → oq AddPainting (motive varint, 위치 1.14 꼴, 2D 방향 byte)
            0x04 => {
                let eid = b.varint()?;
                let u = uuid(&mut b)?;
                let title = b.string(13)?;
                let p = pos18_to14(&mut b)?;
                let d = b.u8()?;
                self.kinds.insert(eid, K16::Obj("painting"));
                let mut o = Out::id(0x03);
                o.varint(eid).uuid(u).varint(tables::motive16(&title)).i64(p).u8(d);
                one(o)
            }
            // ic SpawnPlayer → or AddPlayer (메타 없음) + ra
            0x05 => {
                let eid = b.varint()?;
                let rest = b.take(16 + 24 + 2)?.to_vec();
                self.kinds.insert(eid, K16::Player);
                self.fresh.insert(eid);
                let mut o = Out::id(0x04);
                o.varint(eid).bytes(&rest);
                let mut v = vec![o.0];
                v.extend(self.meta_pkt(eid, K16::Player, &mut b)?);
                Ok(v)
            }
            // jb Statistics: 정품 1.16 은 통계가 바뀔 때 안 보낸다 (물을 때만 — server/play.rs C16 1 → v1165::stats). 버림
            0x07 => Ok(vec![]),
            0x08 => {
                let e = b.varint()?;
                let p = pos18_to14(&mut b)?;
                let mut o = Out::id(0x08);
                o.varint(e).i64(p).bytes(b.rest());
                one(o)
            }
            // ih UpdateTileEntity → oz BlockEntityData (같은 동작 번호 — 1.16 은 깃발 색·침대 색·머리 종류가 블록 상태에)
            0x09 => {
                let (x, y, z) = unpos18(b.i64()?);
                let p = pos14(x, y, z);
                let a = b.u8()?;
                if matches!(a, 5 | 10 | 11) {
                    return Ok(vec![]);
                }
                // ---- s1165b ---- 해골 종류·회전 / 현수막 바탕색은 1.16 블록 상태 — 그 자리 블록을 먼저 고쳐 보낸다
                let mut v = Vec::new();
                if matches!(a, 4 | 6) {
                    if let (Some(&st), Ok((Some(t), _))) = (self.special.get(&(x, y, z)), crate::nbt::read_net(b.rest_peek())) {
                        if let Some(s16) = tile_state(st, &t) {
                            let mut o = Out::id(0x0B);
                            o.i64(p).varint(s16 as i32);
                            v.push(o.0);
                        }
                    }
                }
                let mut o = Out::id(0x09);
                o.i64(p).u8(a).bytes(b.rest());
                v.push(o.0);
                Ok(v)
            }
            // ig BlockAction → ox BlockEvent (블록 = 1.16 블록 레지스트리 번호)
            0x0A => {
                let p = pos18_to14(&mut b)?;
                let (x, y) = (b.u8()?, b.u8()?);
                let blk = b.varint()?;
                let mut o = Out::id(0x0A);
                o.i64(p).u8(x).u8(y).varint(tables::block_reg16(blk));
                one(o)
            }
            0x0B => {
                let p = pos18_to14(&mut b)?;
                let st = b.varint()?;
                let mut o = Out::id(0x0B);
                o.i64(p).varint(tables::state16(st as u16) as i32);
                one(o)
            }
            // ij? ServerDifficulty + bool 잠김 (pa)
            0x0D => {
                let d = b.u8()?;
                let mut o = Out::id(0x0D);
                o.u8(d).bool(false);
                one(o)
            }
            // ii? TabComplete(후보 글들) → pc CommandSuggestions (거래 번호, 시작, 길이, 후보 + 설명 없음)
            0x0E => {
                let n = b.varint()?;
                let mut list = Vec::new();
                for _ in 0..n.clamp(0, 4096) {
                    list.push(b.string(32767)?);
                }
                let Some((tx, text)) = self.sh.lock().unwrap_or_else(|e| e.into_inner()).tab.pop_front() else { return Ok(vec![]) };
                let start = text.rfind(' ').map(|i| i + 1).unwrap_or(if text.starts_with('/') { 1 } else { 0 });
                let mut o = Out::id(0x0F);
                // ---- iscmd2 ---- 정품 Suggestions.empty() = StringRange.at(0) → 빈 목록은 시작 0·길이 0. 자리는 UTF-16 글자 수 (Java String 색인)
                let u16len = |s: &str| s.encode_utf16().count() as i32;
                let (st, len) = if list.is_empty() { (0, 0) } else { (u16len(&text[..start]), u16len(&text[start..])) };
                o.varint(tx).varint(st).varint(len).varint(list.len() as i32);
                for m in &list {
                    let m = if start == 1 { m.strip_prefix('/').unwrap_or(m) } else { m };
                    o.string(m).bool(false);
                }
                one(o)
            }
            // ij Chat → pb (+ UUID 보낸 사람 — 0 = 시스템)
            // ---- s1165b ---- 종류(CHAT/SYSTEM/GAME_INFO)·보낸이·1.16 JSON 꼴은 chat.rs
            0x0F => {
                let j = b.string(262144)?;
                let p = b.i8()?;
                let (j, k, who) = super::chat::chat16(&j, p);
                let mut o = Out::id(0x0E);
                o.string(&j).i8(k).uuid(who);
                one(o)
            }
            0x10 => {
                multi_block(&mut b, &mut self.special)
            }
            // il OpenWindow → qd OpenScreen (메뉴 번호) · 말 창 → pr HorseScreenOpen
            0x13 => {
                let w = b.u8()?;
                let kind = b.string(32)?;
                let title = b.string(32767)?;
                let n = b.u8()?;
                if kind == "EntityHorse" {
                    let e = b.i32()?;
                    let mut o = Out::id(0x1E);
                    o.u8(w).varint(n as i32).i32(e);
                    return one(o);
                }
                let Some(m) = tables::menu16(&kind, n) else {
                    eprintln!("[isrv/1.16.5] 1.16 에 없는 창 {kind} — 안 엶");
                    return Ok(vec![]);
                };
                let mut o = Out::id(0x2D);
                o.varint(w as i32).varint(m).string(&title);
                one(o)
            }
            0x14 => {
                let w = b.u8()?;
                let n = b.i16()?;
                let mut v = Vec::new();
                for _ in 0..n.max(0) {
                    item::slot12_to16(&mut b, &mut v)?;
                }
                let mut o = Out::id(0x13);
                o.u8(w).i16(n).bytes(&v);
                one(o)
            }
            0x16 => {
                let w = b.i8()?;
                let sl = b.i16()?;
                let mut v = Vec::new();
                item::slot12_to16(&mut b, &mut v)?;
                let mut o = Out::id(0x15);
                o.i8(w).i16(sl).bytes(&v);
                one(o)
            }
            // iv SetCooldown → pj (아이템 1.16 번호)
            0x17 => {
                let it = b.varint()?;
                let Some(i16n) = tables::item16(it as i16, 0) else { return Ok(vec![]) };
                let mut o = Out::id(0x16);
                o.varint(i16n).bytes(b.rest());
                one(o)
            }
            0x18 => self.payload(&mut b),
            // iz CustomSound → pl (이름 1.16)
            0x19 => {
                let n = b.string(256)?;
                let n16 = tables::sound_name16(&n);
                // ---- raid1165 ---- 정품 Level.playSound 는 등록된 소리면 늘 ClientboundSoundPacket(번호, 0x51) — 1.12 표에 없어 이름으로 온
                // 1.16 소리(습격 나팔·종·벌집…)도 1.16 등록표에 있으면 번호로. (/playsound 는 cmd13 이 0x18 을 직접 보냄 — 여기 안 옴)
                if let Some(id) = tables::sound16(&n16) {
                    let mut o = Out::id(0x51);
                    o.varint(id).bytes(b.rest());
                    return one(o);
                }
                let mut o = Out::id(0x18);
                o.string(&n16).bytes(b.rest());
                one(o)
            }
            // jf Effect → pu LevelEvent (번호는 1.9 꼴 그대로, data 와 위치만)
            0x21 => {
                let e = b.i32()?;
                let p = pos18_to14(&mut b)?;
                let d = b.i32()?;
                let g = b.bool()?;
                let d16 = match e {
                    2001 => tables::state16_of_12(d) as i32,
                    1010 => if d == 0 { 0 } else { tables::item16(d as i16, 0).unwrap_or(0) },
                    // 연기: 1.12 = 3×3 칸 순번(4 가운데), 1.16 = 3D 방향
                    2000 => match d {
                        1 => 2,
                        3 => 4,
                        5 => 5,
                        7 => 3,
                        _ => 1,
                    },
                    _ => d,
                };
                let mut o = Out::id(0x21);
                o.i32(e).i64(p).i32(d16).bool(g);
                one(o)
            }
            0x22 => particle(&mut b),
            // ji Map → qe? MapItemData (+ 잠김 bool, 표시는 varint 종류·x·z·방향·이름 없음)
            0x24 => {
                let mid = b.varint()?;
                let sc = b.i8()?;
                let tr = b.bool()?;
                let n = b.varint()?;
                let mut o = Out::id(0x25);
                o.varint(mid).i8(sc).bool(tr).bool(false).varint(n);
                for _ in 0..n.clamp(0, 1024) {
                    let tb = b.u8()?;
                    let (x, z) = (b.i8()?, b.i8()?);
                    o.varint((tb >> 4) as i32).i8(x).i8(z).i8((tb & 15) as i8).bool(false);
                }
                o.bytes(b.rest());
                one(o)
            }
            0x2A => {
                let p = pos18_to14(&mut b)?;
                let mut o = Out::id(0x2E);
                o.i64(p);
                one(o)
            }
            // 조합법 책·발전 과제·침대(1.14 부터 메타)는 1.16 꼴로 옮기지 않는다 (1.16 서버 갈래에서 끔 — 미확인)
            0x2B | 0x30 | 0x31 | 0x37 | 0x4D => Ok(vec![]),
            0x3C => {
                let eid = b.varint()?;
                let Some(k) = self.kind_of(eid) else { return Ok(vec![]) };
                Ok(self.meta_pkt(eid, k, &mut b)?.into_iter().collect())
            }
            // kh? Equipment → rd SetEquipment (목록 꼴: byte 칸 | 0x80 = 더 있음)
            0x3F => {
                let eid = b.varint()?;
                let sl = b.varint()?;
                let mut v = Vec::new();
                item::slot12_to16(&mut b, &mut v)?;
                let mut o = Out::id(0x47);
                o.varint(eid).u8(sl as u8).bytes(&v);
                one(o)
            }
            // kc? ScoreboardObjective → ri? (표시 = 글 json, 종류 enum)
            0x42 => {
                let name = b.string(16)?;
                let mode = b.i8()?;
                let mut o = Out::id(0x4A);
                o.string(&name).i8(mode);
                if mode == 0 || mode == 2 {
                    let d = b.string(32)?;
                    let t = b.string(16)?;
                    o.string(&crate::proto::chat_json(&d)).varint(if t == "hearts" { 1 } else { 0 });
                }
                one(o)
            }
            0x44 => teams(&mut b),
            0x46 => {
                let p = pos18_to14(&mut b)?;
                let mut o = Out::id(0x42);
                o.i64(p);
                one(o)
            }
            // kq SoundEffect → rn Sound (1.16 번호, 못 찾으면 pl 이름으로)
            0x49 => {
                let sid = b.varint()?;
                let rest = b.rest();
                match tables::sound16_of12(sid) {
                    Some(n) => {
                        let mut o = Out::id(0x51);
                        o.varint(n).bytes(rest);
                        one(o)
                    }
                    None => Ok(vec![]),
                }
            }
            // kz? EntityProperties → ru (이름 namespaced 1.16)
            0x4E => {
                let eid = b.varint()?;
                let n = b.i32()?;
                let mut list: Vec<(String, f64, Vec<u8>, i32)> = Vec::new();
                for _ in 0..n.clamp(0, 1024) {
                    let k = b.string(64)?;
                    let v = b.f64()?;
                    let m = b.varint()?;
                    let mods = b.take(m.clamp(0, 1024) as usize * 25)?.to_vec();
                    list.push((tables::attr16(&k), v, mods, m));
                }
                // 처음·첫 틱 속성 고르기는 서버 쪽 (mob/track.rs props16 — 몹 나이를 앎). 정품은 빈 패킷을 안 보냄
                if list.is_empty() {
                    return Ok(vec![]);
                }
                let mut o = Out::id(0x58);
                o.varint(eid).i32(list.len() as i32);
                for (k, v, mods, m) in &list {
                    o.string(k).f64(*v).varint(*m).bytes(mods);
                }
                one(o)
            }
            // kw EntityEffect → rv (깃발 비트 4 = 아이콘 보임, MobEffectInstance 기본)
            0x4F => {
                let eid = b.varint()?;
                let (e, a) = (b.i8()?, b.i8()?);
                let d = b.varint()?;
                let f = b.u8()?;
                let mut o = Out::id(0x59);
                o.varint(eid).i8(e).i8(a).varint(d).u8(f | 4);
                one(o)
            }
            0x20 | 0x23 | 0x35 => Ok(vec![]),
            _ => {
                eprintln!("[isrv/1.16.5] 모르는 1.12 패킷 0x{id:02X} 버림");
                Ok(vec![])
            }
        }
    }

    /// 1.12 CustomPayload(문자열 채널) → 1.16 (namespaced 채널, 따로 생긴 패킷)
    fn payload(&mut self, b: &mut Buf) -> io::Result<Vec<Vec<u8>>> {
        let ch = b.string(32767)?;
        let one = |o: Out| -> io::Result<Vec<Vec<u8>>> { Ok(vec![o.0]) };
        match ch.as_str() {
            "MC|Brand" => {
                let mut o = Out::id(0x17);
                o.string("minecraft:brand").bytes(b.rest());
                one(o)
            }
            // MC|StopSound (분류 글, 소리 글) → ro StopSound (깃발 1 분류 2 소리)
            "MC|StopSound" => {
                let cat = b.string(32)?;
                let snd = b.string(256)?;
                let ci = crate::v1122::sound::CATEGORIES.iter().position(|c| *c == cat);
                let mut o = Out::id(0x52);
                o.i8((ci.is_some() as i8) | if snd.is_empty() { 0 } else { 2 });
                if let Some(c) = ci {
                    o.varint(c as i32);
                }
                if !snd.is_empty() {
                    o.string(&tables::sound_name16(&snd));
                }
                one(o)
            }
            // MC|TrList (int 창, byte 수, 거래…) → rt? MerchantOffers (varint 창, 거래 + 1.14 경험치·특별 가격·배수·수요, 레벨·경험치·주민·재보급)
            "MC|TrList" => {
                let w = b.i32()?;
                let n = b.u8()?;
                let mut o = Out::id(0x26);
                o.varint(w).u8(n);
                let mut v = Vec::new();
                for _ in 0..n {
                    item::slot12_to16(b, &mut v)?;
                    item::slot12_to16(b, &mut v)?;
                    let has2 = b.bool()?;
                    v.push(has2 as u8);
                    if has2 {
                        item::slot12_to16(b, &mut v)?;
                    }
                    let dis = b.bool()?;
                    v.push(dis as u8);
                    let (u, m) = (b.i32()?, b.i32()?);
                    v.extend(u.to_be_bytes());
                    v.extend(m.to_be_bytes());
                    v.extend(0i32.to_be_bytes()); // 경험치 (미확인: isrv 는 1.8 거래 — 주민 경험치 없음)
                    v.extend(0i32.to_be_bytes()); // 특별 가격
                    v.extend(0f32.to_be_bytes()); // 가격 배수
                    v.extend(0i32.to_be_bytes()); // 수요
                }
                o.bytes(&v).varint(1).varint(0).bool(false).bool(false);
                one(o)
            }
            "MC|BOpen" => {
                let mut o = Out::id(0x2C);
                o.varint(0);
                one(o)
            }
            // ---- v1165fix ---- 플러그인 채널 등록: 1.13+ 은 namespaced `minecraft:register`/`minecraft:unregister` (본문은 같은 NUL 목록).
            // 그 밖의 namespaced 채널(gesshoku:reg·modfetch·net·content …)은 본문 그대로 pk 로 — 버리면 1.16.5 접속자는 v5 절차를 못 한다
            "REGISTER" | "UNREGISTER" => {
                let mut o = Out::id(0x17);
                o.string(if ch == "REGISTER" { "minecraft:register" } else { "minecraft:unregister" }).bytes(b.rest());
                one(o)
            }
            _ if channel_id16(&ch) => {
                let mut o = Out::id(0x17);
                o.string(&ch).bytes(b.rest());
                one(o)
            }
            _ => Ok(vec![]),
        }
    }
}

/// ---- v1165fix ---- 1.13+ 채널 이름(ResourceLocation: `이름공간:경로`, 소문자·숫자·`_-.`, 경로는 `/` 도)인가. `MC|…` 같은 옛 이름은 아님
fn channel_id16(ch: &str) -> bool {
    let Some((ns, path)) = ch.split_once(':') else { return false };
    !ns.is_empty()
        && !path.is_empty()
        && ns.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"_.-".contains(&c))
        && path.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"/._-".contains(&c))
}

fn remember(sp: &mut HashMap<(i32, i32, i32), u16>, x: i32, y: i32, z: i32, st: u16) {
    if chunk::is_special(st) {
        sp.insert((x, y, z), st);
    } else {
        sp.remove(&(x, y, z));
    }
}

/// ---- s1165b ---- 1.8 해골(144)·현수막(176 서 있는 · 177 벽) + 타일 NBT → 1.16 상태.
/// 해골: 정품 1.13 평탄화 hb BlockEntitySkullFix / agz 의 skull 표 — SkullType 0 해골 1 위더 해골 2 좀비 3 플레이어 4 크리퍼 5 드래곤,
/// 바닥(메타 1)은 회전 = Rot, 벽(메타 2..5)은 방향 그대로. 현수막: Base(염료 손상값 0 = 검정 … 15 = 하양) → 1.16 색 차례 15 − Base
/// (agz 의 banner 표), 회전·방향은 메타 그대로
pub fn tile_state(st: u16, t: &crate::nbt::Compound) -> Option<u32> {
    let id = st >> 4;
    let base = tables::state16(st);
    match id {
        144 => {
            let ty = t.int("SkullType").clamp(0, 5) as u32;
            let wall = (st & 15) >= 2 && (st & 15) <= 5 || (st & 15) >= 10 && (st & 15) <= 13;
            // skeleton_skull 6494 (16 회전) · skeleton_wall_skull 6510 (4 방향) … 종류마다 20 칸
            let (floor0, wall0) = (tables::state_of("minecraft:skeleton_skull")?, tables::state_of("minecraft:skeleton_wall_skull")?);
            if wall {
                Some(wall0 + ty * 20 + base.checked_sub(wall0)?.min(3))
            } else {
                Some(floor0 + ty * 20 + (t.int("Rot") as u32 & 15))
            }
        }
        176 | 177 => {
            let c = 15 - (t.int("Base").clamp(0, 15) as u32);
            let (f0, w0) = (tables::state_of("minecraft:white_banner")?, tables::state_of("minecraft:white_wall_banner")?);
            if id == 176 {
                Some(f0 + c * 16 + base.checked_sub(f0)?.min(15))
            } else {
                Some(w0 + c * 4 + base.checked_sub(w0)?.min(3))
            }
        }
        _ => None,
    }
}

/// 본문이 같고 번호만 바뀐 것: 1.12 → 1.16 (클라 레인 표를 거꾸로, 1.16 패킷 클래스 a(nf)/b(nf) 대조)
fn same12(id: i32) -> Option<i32> {
    Some(match id {
        0x01 => 0x01,
        0x06 => 0x05,
        0x0C => 0x0C,
        0x11 => 0x11,
        0x12 => 0x12,
        0x15 => 0x14,
        0x1A => 0x19,
        0x1B => 0x1A,
        0x1C => 0x1B,
        0x1D => 0x1C,
        0x1E => 0x1D,
        0x1F => 0x1F,
        0x25 => 0x2A,
        0x26 => 0x27,
        0x27 => 0x28,
        0x28 => 0x29,
        0x29 => 0x2B,
        0x2C => 0x30,
        0x2D => 0x31,
        0x2E => 0x32,
        0x2F => 0x34,
        0x32 => 0x36,
        0x33 => 0x37,
        0x34 => 0x38,
        0x36 => 0x3A,
        0x38 => 0x3D,
        0x39 => 0x3E,
        0x3A => 0x3F,
        0x3B => 0x43,
        0x3D => 0x45,
        0x3E => 0x46,
        0x40 => 0x48,
        0x41 => 0x49,
        0x43 => 0x4B,
        0x45 => 0x4D,
        0x47 => 0x4E,
        0x48 => 0x4F,
        0x4A => 0x53,
        0x4B => 0x55,
        0x4C => 0x56,
        _ => return None,
    })
}

/// 1.8/1.12 MultiBlockChange (int cx, int cz, varint 수, (short x<<12|z<<8|y, varint 상태)) → 1.16.2 qr: 섹션마다
/// (long 섹션 위치 x<<42|z<<20|y, bool 빛 안 고침, varint 수, varlong 상태<<12|x<<8|z<<4|y)
fn multi_block(b: &mut Buf, sp: &mut HashMap<(i32, i32, i32), u16>) -> io::Result<Vec<Vec<u8>>> {
    let (cx, cz) = (b.i32()?, b.i32()?);
    let n = b.varint()?;
    // 먼저 다 읽어 기억한다 — ---- gui1165 ---- 문을 놓으면 1.8 서버는 아래·위 칸을 한 묶음(S22)으로 보낸다.
    // 위칸 상태는 아래칸 facing·open 이 있어야 정해진다 (chunk::door_upper, 0x23 갈래와 같음)
    let mut ents = Vec::new();
    for _ in 0..n.clamp(0, 65536) {
        let h = b.u16()?;
        let st = b.varint()?;
        let (x, z, y) = ((h >> 12) as i32 & 15, (h >> 8) as i32 & 15, (h & 255) as i32);
        let raw = if st < 0x10000 { st as u16 } else { 0 };
        remember(sp, cx << 4 | x, y, cz << 4 | z, raw);
        ents.push((x, y, z, st, raw));
    }
    let mut by: std::collections::BTreeMap<i32, Vec<i64>> = Default::default();
    let mut put = |x: i32, y: i32, z: i32, s16: u32| {
        by.entry(y >> 4).or_default().push(((s16 as i64) << 12) | ((x as i64) << 8) | ((z as i64) << 4) | (y as i64 & 15));
    };
    let mut done = std::collections::HashSet::new();
    for &(x, y, z, st, raw) in &ents {
        let (wx, wz) = (cx << 4 | x, cz << 4 | z);
        let below = sp.get(&(wx, y - 1, wz)).copied().unwrap_or(0);
        let s16 = chunk::door_upper(raw, below).unwrap_or_else(|| crate::flat::wire16(st)); // ---- isflat ---- 보존 칸 (0x10000 + 1.16 상태)
        put(x, y, z, s16);
        done.insert((x, y, z));
    }
    // 아래칸만 바뀐 문(열기·닫기): 기억한 위칸을 다시
    for &(x, y, z, _, raw) in &ents {
        if chunk::is_door(raw) && raw & 8 == 0 && !done.contains(&(x, y + 1, z)) {
            if let Some(up) = sp.get(&(cx << 4 | x, y + 1, cz << 4 | z)).copied().and_then(|u| chunk::door_upper(u, raw)) {
                put(x, y + 1, z, up);
            }
        }
    }
    let mut out = Vec::new();
    for (sy, v) in by {
        let sp = ((cx as i64 & 0x3F_FFFF) << 42) | ((cz as i64 & 0x3F_FFFF) << 20) | (sy as i64 & 0xF_FFFF);
        let mut o = Out::id(0x3B);
        o.i64(sp).bool(false).varint(v.len() as i32);
        for x in v {
            o.varlong(x);
        }
        out.push(o.0);
    }
    Ok(out)
}

/// 1.8/1.12 Particles (int 종류, bool 멀리, float×3, float×3 퍼짐, float 속도, int 수, varint 인자…) → 1.16 qc? LevelParticles
/// (int 1.16 종류, bool, **double**×3, float×3, float, int, 종류별 자료: block/falling_dust varint 상태 · dust float×4 · item 슬롯)
fn particle(b: &mut Buf) -> io::Result<Vec<Vec<u8>>> {
    let id = b.i32()?;
    let long = b.bool()?;
    let (x, y, z) = (b.f32()?, b.f32()?, b.f32()?);
    let (mut ox, mut oy, mut oz) = (b.f32()?, b.f32()?, b.f32()?);
    let sp = b.f32()?;
    let n = b.i32()?;
    let Some(name) = tables::particle_name16(id) else { return Ok(vec![]) };
    let Some(p16) = tables::particle16(name) else { return Ok(vec![]) };
    let mut data = Vec::new();
    match name {
        "block" | "falling_dust" => {
            let v = b.varint().unwrap_or(0);
            put_varint(&mut data, tables::state16_of_12(v) as i32);
        }
        "item" => {
            let iid = b.varint().unwrap_or(0);
            let dmg = b.varint().unwrap_or(0);
            item::write16(&mut data, Some(&crate::proto::Item::new(iid as i16, 1, dmg as i16)));
        }
        "dust" => {
            // 1.8 EntityReddustFX: 수 0 이면 퍼짐 = 색 (빨강 0 → 1). 아니면 기본 빨강
            let (r, g, bl) = if n == 0 { (if ox == 0.0 { 1.0 } else { ox }, oy, oz) } else { (1.0, 0.0, 0.0) };
            if n == 0 {
                (ox, oy, oz) = (0.0, 0.0, 0.0);
            }
            for f in [r, g, bl, 1.0f32] {
                data.extend(f.to_be_bytes());
            }
        }
        _ => {}
    }
    let mut o = Out::id(0x22);
    o.i32(p16).bool(long).f64(x as f64).f64(y as f64).f64(z as f64).f32(ox).f32(oy).f32(oz).f32(sp).i32(n).bytes(&data);
    Ok(vec![o.0])
}

/// 1.12 kl Teams → 1.16 ri SetPlayerTeam (표시·앞·뒤 = 글 json, 색 = ChatFormatting 순번 varint, 없음 = 21 RESET)
fn teams(b: &mut Buf) -> io::Result<Vec<Vec<u8>>> {
    let name = b.string(16)?;
    let mode = b.i8()?;
    let mut o = Out::id(0x4C);
    o.string(&name).i8(mode);
    if mode == 0 || mode == 2 {
        let (d, pre, suf) = (b.string(32)?, b.string(16)?, b.string(16)?);
        let ff = b.i8()?;
        let vis = b.string(32)?;
        let coll = b.string(32)?;
        let color = b.i8()?;
        let j = crate::proto::chat_json;
        o.string(&j(&d)).i8(ff).string(&vis).string(&coll).varint(if (0..16).contains(&color) { color as i32 } else { 21 }).string(&j(&pre)).string(&j(&suf));
    }
    o.bytes(b.rest());
    Ok(vec![o.0])
}

/// 명령 트리 pd (brigadier): ---- iscmd ---- cmd13 나무를 그대로 (cmd13/declare.rs). 접속 때는 보낸 이 권한을 몰라 op(4) 나무를 보낸다
/// (정품은 권한으로 거른 나무 — 미확인/다음: 권한별 다시 보내기). 나무에 없는 옛 명령은 글자 + 탐욕 `args`(ask_server).
pub fn command_tree() -> Vec<u8> {
    crate::cmd13::declare::packet(4)
}

/// 클라 → 서버
pub struct C2s {
    inner: crate::v1122::wire::C2s,
    sh: Arc<Mutex<Shared>>,
}

impl C2s {
    pub fn new(sh: Arc<Mutex<Shared>>) -> C2s {
        C2s { inner: crate::v1122::wire::C2s::new(), sh }
    }

    pub fn inbound(&mut self, body: &[u8]) -> io::Result<Option<Vec<u8>>> {
        match self.to12(body) {
            Ok(Some(b12)) => Ok(self.inner.inbound(&b12)),
            Ok(None) => Ok(None),
            Err(e) => {
                eprintln!("[isrv/1.16.5] 받은 패킷 0x{:02X} 고쳐 쓰기 실패: {e}", body.first().copied().unwrap_or(0));
                Ok(None)
            }
        }
    }

    fn set_pos(&self, x: f64, y: f64, z: f64) {
        self.sh.lock().unwrap_or_else(|e| e.into_inner()).pos = Some((x, y, z));
    }

    /// 1.16 본문 → 1.12 본문 (None = 버림). 번호: 1.16 Serverbound 등록 순서 (클라 레인 §1·§9)
    fn to12(&mut self, body: &[u8]) -> io::Result<Option<Vec<u8>>> {
        let mut b = Buf::new(body);
        let id = b.varint()?;
        let to = |n: i32, rest: &[u8]| -> io::Result<Option<Vec<u8>>> {
            let mut o = Out::id(n);
            o.bytes(rest);
            Ok(Some(o.0))
        };
        match id {
            0x00 => to(0x00, b.rest()),
            0x03 => to(0x02, b.rest()),
            0x04 => to(0x03, b.rest()),
            // sg ClientInformation = 1.12 lc 같은 꼴 (언어·시야·채팅 enum·색·스킨·주손)
            0x05 => to(0x04, b.rest()),
            // sh CommandSuggestion (거래 번호, 글) → 1.12 kz (글, assumeCommand 거짓, 위치 없음)
            0x06 => {
                let tx = b.varint()?;
                let t = b.string(32500)?;
                self.sh.lock().unwrap_or_else(|e| e.into_inner()).tab.push_back((tx, t.clone()));
                let mut o = Out::id(0x01);
                o.string(&t).bool(false).bool(false);
                Ok(Some(o.0))
            }
            0x07 => to(0x05, b.rest()),
            0x08 => to(0x06, b.rest()),
            // sk ContainerClick: ubyte 창, short 칸, byte 단추, short 동작, varint 모드, 슬롯(1.13) → 1.12 lf
            0x09 => {
                let w = b.u8()?;
                let sl = b.i16()?;
                let btn = b.u8()?;
                let act = b.i16()?;
                let mode = b.varint()?;
                let mut o = Out::id(0x07);
                o.u8(w).i16(sl).u8(btn).i16(act).varint(mode);
                item::slot16_to12(&mut b, &mut o)?;
                Ok(Some(o.0))
            }
            0x0A => to(0x08, b.rest()),
            // sm CustomPayload: minecraft:brand → MC|Brand. ---- v1165fix ---- minecraft:register/unregister → REGISTER/UNREGISTER,
            // namespaced 채널(gesshoku:* 등)은 본문 그대로 (서버 속 C17 처리기가 이름으로 고른다 — 모르는 채널은 거기서 무시)
            0x0B => {
                let ch = b.string(32767)?;
                let to_ch = match ch.as_str() {
                    "minecraft:brand" => "MC|Brand",
                    "minecraft:register" => "REGISTER",
                    "minecraft:unregister" => "UNREGISTER",
                    // 1.8 C17 채널 글은 20자까지 (server/play.rs) — 넘는 이름은 서버 속 해석이 실패하므로 버림
                    c if channel_id16(c) && !c.starts_with("minecraft:") && c.chars().count() <= 20 => c,
                    _ => return Ok(None),
                };
                let mut o = Out::id(0x09);
                o.string(to_ch).bytes(b.rest());
                Ok(Some(o.0))
            }
            // sp Interact: 끝 bool 웅크림(1.16) 빼기 → 1.12 li
            0x0E => {
                let r = b.rest();
                to(0x0A, &r[..r.len().saturating_sub(1)])
            }
            0x10 => to(0x0B, b.rest()),
            // st 이동 (Pos·PosRot·Rot·onGround) → 1.12 0x0D·0x0E·0x0F·0x0C
            0x12 | 0x13 => {
                let (x, y, z) = (b.f64()?, b.f64()?, b.f64()?);
                self.set_pos(x, y, z);
                to(if id == 0x12 { 0x0D } else { 0x0E }, &body[1..])
            }
            0x14 => to(0x0F, b.rest()),
            0x15 => to(0x0C, b.rest()),
            0x16 => to(0x10, b.rest()),
            0x17 => to(0x11, b.rest()),
            // sy PlayerAbilities: byte 깃발만 → 1.12 lr (깃발, 나는 속도, 걷는 속도 — 서버는 깃발만 봄)
            0x1A => {
                let f = b.i8()?;
                let mut o = Out::id(0x13);
                o.i8(f).f32(0.05).f32(0.1);
                Ok(Some(o.0))
            }
            // sz PlayerAction: varint 상태, 위치(1.14), byte 면 → 1.12 lp
            0x1B => {
                let st = b.varint()?;
                let (x, y, z) = unpos14(b.i64()?);
                let f = b.u8()?;
                let mut o = Out::id(0x14);
                o.varint(st).pos(x, y, z).u8(f);
                Ok(Some(o.0))
            }
            0x1C => to(0x15, b.rest()),
            0x1D => to(0x16, b.rest()),
            // tc? RenameItem (모루) → MC|ItemName
            0x20 => {
                let n = b.string(32767)?;
                let mut o = Out::id(0x09);
                o.string("MC|ItemName").string(&n);
                Ok(Some(o.0))
            }
            0x21 => to(0x18, b.rest()),
            // th? SelectTrade → MC|TrSel (int)
            0x23 => {
                let n = b.varint()?;
                let mut o = Out::id(0x09);
                o.string("MC|TrSel").i32(n);
                Ok(Some(o.0))
            }
            // ti? SetBeacon → MC|Beacon (int, int)
            0x24 => {
                let (p, s2) = (b.varint()?, b.varint()?);
                let mut o = Out::id(0x09);
                o.string("MC|Beacon").i32(p).i32(s2);
                Ok(Some(o.0))
            }
            0x25 => to(0x1A, b.rest()),
            // tm SetCreativeModeSlot: short 칸, 슬롯(1.13) → 1.12 lw
            0x28 => {
                let sl = b.i16()?;
                let mut o = Out::id(0x1B);
                o.i16(sl);
                item::slot16_to12(&mut b, &mut o)?;
                Ok(Some(o.0))
            }
            // tp SignUpdate: 위치(1.14), 글 4줄 → 1.12 lx
            0x2B => {
                let (x, y, z) = unpos14(b.i64()?);
                let mut o = Out::id(0x1C);
                o.pos(x, y, z);
                for _ in 0..4 {
                    let l = b.string(384)?;
                    o.string(&l);
                }
                Ok(Some(o.0))
            }
            0x2C => to(0x1D, b.rest()),
            0x2D => to(0x1E, b.rest()),
            // ts UseItemOn: varint 손, 위치(1.14), varint 면, float×3, bool 안쪽 → 1.12 ma (위치, 면, 손, float×3)
            0x2E => {
                let hand = b.varint()?;
                let (x, y, z) = unpos14(b.i64()?);
                let f = b.varint()?;
                let (cx, cy, cz) = (b.f32()?, b.f32()?, b.f32()?);
                let mut o = Out::id(0x1F);
                o.pos(x, y, z).varint(f).varint(hand).f32(cx).f32(cy).f32(cz);
                Ok(Some(o.0))
            }
            0x2F => to(0x20, b.rest()),
            // ---- sp1165b ---- tc RecipeBookChangeSettings(0x1E)·td RecipeBookSeenRecipe(0x1F) → 1.12 사용자 채널 (서버 속 C17 → v1165::rbook::on_plugin)
            0x1E | 0x1F => {
                let mut o = Out::id(0x09);
                o.string(super::rbook::CHANNEL).u8(id as u8).bytes(b.rest());
                Ok(Some(o.0))
            }
            _ => Ok(None),
        }
    }
}

impl crate::ver::WireDown for S2c {
    fn down(&mut self, body18: &[u8]) -> Vec<Vec<u8>> {
        self.out(body18)
    }
}

impl crate::ver::WireUp for C2s {
    fn up(&mut self, body: &[u8]) -> io::Result<Option<Vec<u8>>> {
        self.inbound(body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn login_success_uuid_int4() {
        let mut t = S2c::new(Arc::default());
        let mut o = Out::id(0x02);
        o.string("12345678-9abc-def0-1234-56789abcdef0").string("bob");
        let r = t.out(&o.0);
        let mut b = Buf::new(&r[0]);
        assert_eq!(b.varint().unwrap(), 0x02);
        assert_eq!(uuid(&mut b).unwrap(), 0x123456789abcdef0123456789abcdef0);
        assert_eq!(b.string(16).unwrap(), "bob");
    }

    #[test]
    fn join_has_codec_and_tags() {
        let mut t = S2c::playing();
        let mut o = Out::id(0x01);
        o.i32(7).u8(1).i8(0).u8(2).u8(20).string("flat").bool(false);
        assert!(t.out(&o.0).is_empty(), "접속 묶음은 첫 청크까지 잡아 둠");
        // 시간(4E·청크 뒤 묶음)·든 칸(3F·청크 앞) 다음 첫 청크 → 정품 차례
        let mut tm = Out::id(0x03);
        tm.i64(0).i64(0);
        assert!(t.out(&tm.0).is_empty());
        let mut h = Out::id(0x09);
        h.i8(0);
        assert!(t.out(&h.0).is_empty());
        let mut data = Vec::new();
        data.extend(std::iter::repeat_n(0u8, 8192 + 4096 + 256));
        let mut c = Out::id(0x21);
        c.i32(0).i32(0).bool(true).u16(1).varint(data.len() as i32).bytes(&data);
        let all = t.out(&c.0);
        assert_eq!(all.iter().map(|p| p[0]).collect::<Vec<_>>(), vec![0x24, 0x3F, 0x5B, 0x23, 0x20, 0x4E]);
        let r = all[..3].iter().filter(|p| p[0] != 0x3F).cloned().collect::<Vec<_>>();
        assert_eq!(r.len(), 2);
        let mut b = Buf::new(&r[0]);
        assert_eq!(b.varint().unwrap(), 0x24);
        assert_eq!((b.i32().unwrap(), b.bool().unwrap(), b.u8().unwrap(), b.i8().unwrap()), (7, false, 1, -1));
        assert_eq!(b.varint().unwrap(), 3);
        for _ in 0..3 {
            b.string(64).unwrap();
        }
        let (c, n) = crate::nbt::read_net(b.rest_peek()).unwrap();
        assert!(c.unwrap().compound("minecraft:worldgen/biome").is_some());
        b.take(n).unwrap();
        let (d, n) = crate::nbt::read_net(b.rest_peek()).unwrap();
        assert!(d.unwrap().has("has_skylight"), "오버월드 차원 종류");
        b.take(n).unwrap();
        assert_eq!(b.string(64).unwrap(), "minecraft:overworld");
        b.i64().unwrap();
        assert_eq!(b.varint().unwrap(), 20);
        b.varint().unwrap();
        assert_eq!((b.bool().unwrap(), b.bool().unwrap(), b.bool().unwrap(), b.bool().unwrap()), (false, true, false, true));
        assert_eq!(r[1][0], 0x5B);
    }

    /// ---- bug19 ---- 리스폰(S07) 뒤에도 내 eid 의 메타가 1.16 ra(0x44) 로 간다 — 예전엔 kinds.clear() 가 내 eid 까지 지워 버렸다
    #[test]
    fn own_meta_after_respawn() {
        let mut t = S2c::playing();
        let mut o = Out::id(0x01);
        o.i32(7).u8(0).i8(0).u8(2).u8(20).string("flat").bool(false);
        t.out(&o.0);
        let mut c = Out::id(0x21);
        c.i32(0).i32(0).bool(true).u16(1).varint(8192 + 4096 + 256).bytes(&vec![0u8; 8192 + 4096 + 256]);
        t.out(&c.0);
        let meta = |t: &mut S2c, f: i8| {
            let mut m = Out::id(0x1C);
            m.varint(7).u8(0).i8(f).u8(0x7F);
            t.out(&m.0).into_iter().filter(|p| p[0] == 0x44).count()
        };
        assert_eq!(meta(&mut t, -128), 1, "리스폰 전 내 깃발");
        let mut r = Out::id(0x07);
        r.i32(0).u8(2).u8(0).string("flat");
        t.out(&r.0);
        assert_eq!(meta(&mut t, 0), 1, "리스폰 뒤 내 깃발도 감");
    }

    #[test]
    fn poslook_sets_center_and_keepalive() {
        let mut t = S2c::playing();
        let mut o = Out::id(0x08);
        o.f64(100.0).f64(64.0).f64(-40.0).f32(0.0).f32(0.0).u8(0);
        let r = t.out(&o.0);
        assert_eq!(r.len(), 2);
        assert_eq!(r[0][0], 0x34, "정품: 위치 먼저, 시야 가운데는 그 뒤 (ChunkMap.move)");
        let mut b = Buf::new(&r[1]);
        assert_eq!((b.varint().unwrap(), b.varint().unwrap(), b.varint().unwrap()), (0x40, 6, -3), "시야 가운데 청크");
        // 같은 청크에서 섹션 y 만 바뀌어도 다시 보낸다 (gp.s() asLong 비교)
        let mut o = Out::id(0x08);
        o.f64(100.0).f64(80.0).f64(-40.0).f32(0.0).f32(0.0).u8(0);
        let r = t.out(&o.0);
        assert_eq!((r.len(), r[1][0]), (2, 0x40));
        let mut o = Out::id(0x08);
        o.f64(101.0).f64(81.0).f64(-41.0).f32(0.0).f32(0.0).u8(0);
        assert_eq!(t.out(&o.0).len(), 1, "같은 섹션이면 안 보냄");
        let mut o = Out::id(0x00);
        o.varint(5);
        let r = t.out(&o.0);
        assert_eq!(r, vec![{
            let mut o = Out::id(0x1F);
            o.i64(5);
            o.0
        }]);
    }

    #[test]
    fn block_change_and_multi() {
        let mut t = S2c::playing();
        let mut o = Out::id(0x23);
        o.pos(1, 70, -2).varint(1 << 4);
        let r = t.out(&o.0);
        let mut b = Buf::new(&r[0]);
        assert_eq!(b.varint().unwrap(), 0x0B);
        assert_eq!(unpos14(b.i64().unwrap()), (1, 70, -2));
        assert_eq!(b.varint().unwrap(), 1, "1.16 돌");
        let mut o = Out::id(0x22);
        o.i32(-1).i32(2).varint(2).u16((3 << 12) | (4 << 8) | 5).varint(16).u16((3 << 12) | (4 << 8) | 40).varint(0);
        let r = t.out(&o.0);
        assert_eq!(r.len(), 2, "섹션 0 과 2");
        let mut b = Buf::new(&r[0]);
        assert_eq!(b.varint().unwrap(), 0x3B);
        let sp = b.i64().unwrap();
        assert_eq!((sp >> 42, (sp << 22) >> 42, (sp << 44) >> 44), (-1, 2, 0));
    }

    /// ---- gui1165 ---- 문을 놓으면 1.8 서버는 아래(64:1)·위(64:9)를 한 S22 로 — 위칸은 아래칸 facing 으로 (정품 1.16 #23, 0x23 갈래와 같음)
    #[test]
    fn 여러블록_문_위칸_1165() {
        let mut t = S2c::playing();
        let mut o = Out::id(0x22);
        o.i32(0).i32(0).varint(2).u16((1 << 12) | (2 << 8) | 70).varint(64 << 4 | 1).u16((1 << 12) | (2 << 8) | 71).varint(64 << 4 | 9);
        let r = t.out(&o.0);
        let mut b = Buf::new(&r[0]);
        assert_eq!(b.varint().unwrap(), 0x3B);
        b.i64().unwrap();
        b.bool().unwrap();
        assert_eq!(b.varint().unwrap(), 2);
        let mut vl = || {
            let (mut v, mut sh) = (0i64, 0);
            loop {
                let x = b.u8().unwrap();
                v |= ((x & 0x7F) as i64) << sh;
                sh += 7;
                if x & 0x80 == 0 {
                    return v;
                }
            }
        };
        let lo = (vl() >> 12) as u32;
        let up = (vl() >> 12) as u32;
        assert_eq!(chunk::door_upper(64 << 4 | 9, 64 << 4 | 1), Some(up));
        assert_eq!(up + 8, lo, "위칸 = 아래칸에서 half 만 upper");
    }

    #[test]
    fn spawn_mob_meta_split() {
        let mut t = S2c::playing();
        let mut o = Out::id(0x0F);
        o.varint(12).u8(54).i32(32).i32(64).i32(-32).i8(0).i8(0).i8(0).i16(0).i16(0).i16(0);
        o.u8(0x7F);
        let r = t.out(&o.0);
        let mut b = Buf::new(&r[0]);
        assert_eq!(b.varint().unwrap(), 0x02);
        assert_eq!(b.varint().unwrap(), 12);
        b.take(16).unwrap();
        assert_eq!(b.varint().unwrap(), tables::ent16("zombie").unwrap());
        assert_eq!((b.f64().unwrap(), b.f64().unwrap(), b.f64().unwrap()), (1.0, 2.0, -1.0));
    }

    #[test]
    fn inbound_chain() {
        let mut c = C2s::new(Arc::default());
        // 1.16 UseItemOn → 1.8.9 C08
        let mut o = Out::id(0x2E);
        o.varint(0).i64(pos14(1, 64, 2)).varint(1).f32(0.5).f32(1.0).f32(0.25).bool(false);
        let r = c.inbound(&o.0).unwrap().unwrap();
        let mut w = Out::id(0x08);
        w.pos(1, 64, 2).u8(1).slot(None).u8(8).u8(16).u8(4);
        assert_eq!(r, w.0);
        // 1.16 PlayerAction 부수기 시작 → C07
        let mut o = Out::id(0x1B);
        o.varint(0).i64(pos14(-5, 3, 9)).u8(1);
        let r = c.inbound(&o.0).unwrap().unwrap();
        let mut w = Out::id(0x07);
        w.u8(0).pos(-5, 3, 9).u8(1);
        assert_eq!(r, w.0);
        // keepalive long → C00 varint
        let mut o = Out::id(0x10);
        o.i64(42);
        assert_eq!(c.inbound(&o.0).unwrap().unwrap(), vec![0x00, 42]);
        // 공격 (웅크림 bool 끝) → C02
        let mut o = Out::id(0x0E);
        o.varint(9).varint(1).bool(true);
        assert_eq!(c.inbound(&o.0).unwrap().unwrap(), vec![0x02, 9, 1]);
        // 이동 → C04 + 자리 기억
        let mut o = Out::id(0x12);
        o.f64(33.0).f64(5.0).f64(-1.0).bool(true);
        let r = c.inbound(&o.0).unwrap().unwrap();
        assert_eq!(r[0], 0x04);
        assert_eq!(c.sh.lock().unwrap().pos, Some((33.0, 5.0, -1.0)));
    }

    /// ---- v1165fix ---- 플러그인 채널: 1.16 minecraft:register ↔ 1.8 REGISTER, gesshoku:* 는 양쪽 그대로 (모드 v5 접속 절차)
    #[test]
    fn plugin_channels_both_ways() {
        let mut c = C2s::new(Arc::default());
        let c17 = |ch: &str, d: &[u8]| {
            let mut w = Out::id(0x17);
            w.string(ch).bytes(d);
            w.0
        };
        let mut o = Out::id(0x0B);
        o.string("minecraft:register").bytes(b"gesshoku:reg\0gesshoku:modfetch");
        assert_eq!(c.inbound(&o.0).unwrap().unwrap(), c17("REGISTER", b"gesshoku:reg\0gesshoku:modfetch"));
        let mut o = Out::id(0x0B);
        o.string("gesshoku:reg").bytes(&[2, 0]);
        assert_eq!(c.inbound(&o.0).unwrap().unwrap(), c17("gesshoku:reg", &[2, 0]));
        // 1.8 C17 채널은 20자까지 — 긴 이름·minecraft: 의 모르는 채널은 버림
        let mut o = Out::id(0x0B);
        o.string("gesshoku:aaaaaaaaaaaaaaaaaaaa").bytes(&[1]);
        assert_eq!(c.inbound(&o.0).unwrap(), None);
        let mut o = Out::id(0x0B);
        o.string("minecraft:debug/paths").bytes(&[1]);
        assert_eq!(c.inbound(&o.0).unwrap(), None);
        // 보내기: S3F REGISTER → pk minecraft:register, gesshoku:reg → pk 그대로, MC|… 모르는 것은 버림
        let mut t = S2c::playing();
        let s3f = |ch: &str, d: &[u8]| {
            let mut w = Out::id(0x3F);
            w.string(ch).bytes(d);
            w.0
        };
        let pk = |ch: &str, d: &[u8]| {
            let mut w = Out::id(0x17);
            w.string(ch).bytes(d);
            w.0
        };
        assert_eq!(t.out(&s3f("REGISTER", b"gesshoku:reg\0gesshoku:modfetch")), vec![pk("minecraft:register", b"gesshoku:reg\0gesshoku:modfetch")]);
        assert_eq!(t.out(&s3f("gesshoku:reg", &[1, 2, 3])), vec![pk("gesshoku:reg", &[1, 2, 3])]);
        assert_eq!(t.out(&s3f("gesshoku:net", &[9])), vec![pk("gesshoku:net", &[9])]);
        assert!(t.out(&s3f("MC|Nope", &[9])).is_empty());
    }

    #[test]
    fn creative_slot_inbound() {
        let mut c = C2s::new(Arc::default());
        let stone = (0..2000).find(|&i| tables::item_name16(i) == Some("stone")).unwrap();
        let mut o = Out::id(0x28);
        o.i16(36).u8(1).varint(stone).i8(64).u8(0);
        let r = c.inbound(&o.0).unwrap().unwrap();
        let mut w = Out::id(0x10);
        w.i16(36).slot(Some(&crate::proto::Item::new(1, 64, 0)));
        assert_eq!(r, w.0);
    }

    #[test]
    fn tab_complete_round() {
        let sh: Arc<Mutex<Shared>> = Arc::default();
        let mut c = C2s::new(sh.clone());
        let mut t = S2c::new(sh);
        let mut o = Out::id(0x02);
        o.string("00000000-0000-0000-0000-000000000001").string("t");
        t.out(&o.0);
        let mut o = Out::id(0x06);
        o.varint(3).string("/tp Bo");
        let r = c.inbound(&o.0).unwrap().unwrap();
        assert_eq!(r[0], 0x14);
        let mut o = Out::id(0x3A);
        o.varint(1).string("Bob");
        let r = t.out(&o.0);
        let mut b = Buf::new(&r[0]);
        assert_eq!(b.varint().unwrap(), 0x0F);
        assert_eq!((b.varint().unwrap(), b.varint().unwrap(), b.varint().unwrap(), b.varint().unwrap()), (3, 4, 2, 1));
        assert_eq!(b.string(16).unwrap(), "Bob");
    }

    #[test]
    fn skull_banner_states() {
        // ---- s1165b ---- 해골·현수막: 타일 NBT → 1.16 상태 (data/blocks1165.json 번호)
        let mut t = crate::nbt::Compound::default();
        t.set("SkullType", crate::nbt::Tag::Byte(2));
        t.set("Rot", crate::nbt::Tag::Byte(5));
        assert_eq!(tile_state((144 << 4) | 1, &t), Some(6534 + 5), "좀비 머리 바닥 회전 5");
        assert_eq!(tile_state((144 << 4) | 3, &t), Some(6550 + 1), "좀비 벽 머리 (메타 3 = 남)");
        let mut b = crate::nbt::Compound::default();
        b.set("Base", crate::nbt::Tag::Int(1));
        assert_eq!(tile_state((176 << 4) | 3, &b), Some(8125 + 3), "빨강(염료 1) 서 있는 현수막");
        assert_eq!(tile_state((177 << 4) | 2, &b), Some(8213), "빨강 벽 현수막 북");
        // 청크 → 타일 패킷 순서로: 0x0B 고침 + 0x09
        let mut s2 = S2c::playing();
        s2.special.insert((1, 5, 2), (144 << 4) | 1);
        let mut o = Out::id(0x35);
        o.pos(1, 5, 2).u8(4);
        o.bytes(&crate::nbt::write(&t));
        let r = s2.out(&o.0);
        assert_eq!(r.iter().map(|p| p[0]).collect::<Vec<_>>(), vec![0x0B, 0x09]);
    }

    #[test]
    fn command_tree_shape() {
        let t = command_tree();
        let mut b = Buf::new(&t);
        assert_eq!(b.varint().unwrap(), 0x10);
        let n = b.varint().unwrap();
        assert!(n > 10);
        assert_eq!(b.u8().unwrap(), 0, "뿌리");
        assert!(b.varint().unwrap() > 10, "뿌리 자식 = 명령들");
    }

    #[test]
    fn camera_0x43_maps_to_1165_0x3e() {
        let mut t = S2c::playing();
        let mut o = Out::id(0x43);
        o.varint(42);
        let out = t.out(&o.0);
        assert_eq!(out.len(), 1);
        let mut b = Buf::new(&out[0]);
        assert_eq!(b.varint().unwrap(), 0x3E, "1.16.5 qu SetCamera");
        assert_eq!(b.varint().unwrap(), 42);
    }
}
