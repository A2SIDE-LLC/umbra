//! 와이어 고쳐 쓰기: isrv 게임 코드가 만든 1.8.9(47) 놀이 패킷 본문 ↔ 1.12.2(340) 본문.
//! 연결의 쓰기 스레드가 `S2c::out`, 읽기 스레드가 `C2s::inbound` 를 부른다 (conn.rs). 버전은 서버를 띄울 때 정해진다.
//! 번호표: 클라 레인 docs/lanes/v1122.md §1 (정품 1.12.2 gx 등록 순서) 을 거꾸로. 바뀐 형식은 각 1.12 패킷 클래스의
//! b(gy)/a(gy) 와 대조 (hx·ia·ic·ib·hy·hz·jh·jq·kl·kp·kw·ji·ks·kg·kq·ix·jb·kk·ke — docs/lanes/isrv-v1122.md §1.1).

use super::meta::{self, Kind, V12};
use super::{chunk, item, sound};
use crate::proto::{Buf, Item, Out};
use std::collections::HashMap;
use std::io;

/// 본문 형식이 같은 S2C: 1.8.9 번호 → 1.12 번호 (그대로 옮김)
/// 1.12.2 서버 채팅 위치 (위 out_inner 주석). 행동 막대(2)는 그대로
pub(crate) fn chat_pos112(j: &str, pos: i8) -> i8 {
    if pos == 2 {
        return 2;
    }
    let key = serde_json::from_str::<serde_json::Value>(j).ok().and_then(|v| v.get("translate").and_then(|k| k.as_str()).map(str::to_string));
    if key.as_deref() == Some("chat.type.text") {
        0
    } else {
        1
    }
}

fn same_s2c(id: i32) -> Option<i32> {
    Some(match id {
        0x02 => 0x0F,
        0x03 => 0x47,
        0x05 => 0x46,
        0x06 => 0x41,
        0x07 => 0x35,
        0x09 => 0x3A,
        0x0A => 0x30,
        0x12 => 0x3E,
        0x13 => 0x32,
        0x14 => 0x25,
        0x16 => 0x28,
        0x19 => 0x36,
        0x1A => 0x1B,
        0x1E => 0x33,
        0x1F => 0x40,
        0x20 => 0x4E,
        0x22 => 0x10,
        0x23 => 0x0B,
        0x24 => 0x0A,
        0x25 => 0x08,
        0x27 => 0x1C,
        0x2A => 0x22,
        0x2B => 0x1E,
        0x2D => 0x13,
        0x2E => 0x12,
        0x31 => 0x15,
        0x32 => 0x11,
        0x35 => 0x09,
        0x36 => 0x2A,
        0x38 => 0x2E,
        0x39 => 0x2C,
        0x3A => 0x0E,
        0x3B => 0x42,
        0x3C => 0x45,
        0x3D => 0x3B,
        0x3F => 0x18,
        0x40 => 0x1A,
        0x41 => 0x0D,
        0x42 => 0x2D,
        0x43 => 0x39,
        0x44 => 0x38,
        0x47 => 0x4A,
        0x48 => 0x34,
        _ => return None,
    })
}

/// Internal S28 effect IDs for 1.12.2 door/trapdoor/fence-gate separation (mapped by `effect_id`).
pub const FX_IRON_DOOR_OPEN: i32 = 1050;
pub const FX_IRON_DOOR_CLOSE: i32 = 1051;
pub const FX_WOOD_TRAPDOOR_OPEN: i32 = 1052;
pub const FX_WOOD_TRAPDOOR_CLOSE: i32 = 1053;
pub const FX_FENCE_GATE_OPEN: i32 = 1054;
pub const FX_FENCE_GATE_CLOSE: i32 = 1055;
pub const FX_IRON_TRAPDOOR_OPEN: i32 = 1056;
pub const FX_IRON_TRAPDOOR_CLOSE: i32 = 1057;

/// Choose the S28 effect ID for opening/closing a door, trapdoor, or fence gate.
pub fn door_fx_id(block_id: u16, open: bool, v12: bool) -> i32 {
    if !v12 {
        return if open { 1003 } else { 1006 };
    }
    match (block_id, open) {
        (71, true) => FX_IRON_DOOR_OPEN,
        (71, false) => FX_IRON_DOOR_CLOSE,
        (96, true) => FX_WOOD_TRAPDOOR_OPEN,
        (96, false) => FX_WOOD_TRAPDOOR_CLOSE,
        (107 | 183..=187, true) => FX_FENCE_GATE_OPEN,
        (107 | 183..=187, false) => FX_FENCE_GATE_CLOSE,
        (167, true) => FX_IRON_TRAPDOOR_OPEN,
        (167, false) => FX_IRON_TRAPDOOR_CLOSE,
        (_, true) => 1003,
        (_, false) => 1006,
    }
}

/// S28 Effect 번호: 1.8.9 bfr.a(wn,int,cj,int) ↔ 1.12.2 buy.a(aed,int,et,int) 의 같은 소리 자리
pub fn effect_id(id: i32) -> i32 {
    match id {
        1003 => 1006, // random.door_open → block.wooden_door.open
        1004 => 1009, // random.fizz → block.fire.extinguish
        1005 => 1010, // 음반
        1006 => 1012, // random.door_close → block.wooden_door.close
        1007 => 1015, // mob.ghast.charge → entity.ghast.warn
        1008 => 1016, // mob.ghast.fireball → entity.ghast.shoot
        1009 => 1018, // 작은 화염구 → entity.blaze.shoot
        1010 => 1019,
        1011 => 1020,
        1012 => 1021,
        1013 => 1023, // 위더 생성 (전역)
        1014 => 1024,
        1015 => 1025,
        1016 => 1026,
        1017 => 1027,
        1018 => 1028, // 드래곤 죽음 (전역) — 미확인
        1020 => 1029,
        1021 => 1030,
        1022 => 1031,
        FX_IRON_DOOR_OPEN => 1005,
        FX_IRON_DOOR_CLOSE => 1011,
        FX_WOOD_TRAPDOOR_OPEN => 1007,
        FX_WOOD_TRAPDOOR_CLOSE => 1013,
        FX_FENCE_GATE_OPEN => 1008,
        FX_FENCE_GATE_CLOSE => 1014,
        FX_IRON_TRAPDOOR_OPEN => 1036,
        FX_IRON_TRAPDOOR_CLOSE => 1037,
        x => x,
    }
}

/// 엔티티 번호로 만드는 UUID (1.12 SpawnObject·SpawnMob 에 필요. 정품은 엔티티마다 무작위 UUID — 클라는 비교에만 쓴다)
fn ent_uuid(eid: i32) -> u128 {
    // 위 64비트 "mc189rs" + 판 4, 아래 64비트 변형 비트 10 + 엔티티 번호
    (0x6d63_3138_3972_4000u128 << 64) | (0x8000_0000_0000_0000u64 | eid as u32 as u64) as u128
}

fn fix(v: i32) -> f64 {
    v as f64 / 32.0
}

/// 1.12.2 전용 패킷(1.8.9 에 없는 것 — SetCooldown 등)을 그대로 보내려고 감싸는 isrv 전용 번호
pub const RAW12: i32 = 0xF0;

/// 이미 1.12.2 형식인 본문을 감싼다 (S2c 가 벗겨서 그대로 보냄)
pub fn raw12(o: Out) -> Out {
    let mut w = Out::id(RAW12);
    w.bytes(&o.0);
    w
}

/// 서버 → 클라 고쳐 쓰기 (연결마다 하나)
#[derive(Default)]
pub struct S2c {
    /// 엔티티 번호 → (종류, 1.12 몹 번호)
    kinds: HashMap<i32, (Kind, i32)>,
    /// 탈것 → 승객 (1.12 SetPassengers 는 목록 통째)
    passengers: HashMap<i32, Vec<i32>>,
    /// 지금 차원에 하늘빛이 있나 (JoinGame·Respawn 의 차원 0)
    pub sky: bool,
    /// 텔레포트 번호 (jq: 연결마다 늘어남)
    tp: i32,
    pub own_eid: i32,
    /// 로그인 성공(S02) 을 보냈나 — 그 전 본문은 로그인 단계라 그대로 (conn.login_accept 의 S02 가 같은 길로 온다)
    play: bool,
}

fn rd_slot(b: &mut Buf) -> io::Result<Option<Item>> {
    Ok(b.slot()?.map(|i| item::to_1122(&i)))
}

impl S2c {
    pub fn new() -> S2c {
        S2c { sky: true, ..Default::default() }
    }

    /// 시험용: 로그인 단계를 건너뛴 상태
    #[cfg(test)]
    pub fn playing() -> S2c {
        S2c { sky: true, play: true, ..Default::default() }
    }

    /// 1.8.9 본문 하나 → 1.12 본문 0..n 개 (형식이 깨진 것은 버림)
    pub fn out(&mut self, body: &[u8]) -> Vec<Vec<u8>> {
        if !self.play {
            self.play = body.first() == Some(&0x02);
            return vec![body.to_vec()];
        }
        match self.out_inner(body) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("[isrv/1.12.2] 보내는 패킷 0x{:02X} 고쳐 쓰기 실패: {e}", body.first().copied().unwrap_or(0));
                Vec::new()
            }
        }
    }

    fn out_inner(&mut self, body: &[u8]) -> io::Result<Vec<Vec<u8>>> {
        let mut b = Buf::new(body);
        let id = b.varint()?;
        // ---- iscmd2 ---- 채팅 위치: 1.12.2 서버(PlayerList — 1.12 난독 이름은 미확인)는 플레이어 말(sendChatMsgImpl(c, false), chat.type.text)만 CHAT(0),
        // 나머지 sendMessage(c) — 명령 피드백·/say·/me·들어옴·죽음 — 는 SYSTEM(1). 정품 1.12.2 서버 봇 대조로 확인 (isrv 는 1.8 본문이라 늘 0)
        if id == 0x02 && crate::ver::current() == crate::ver::SrvVer::V1_12_2 {
            let j = b.string(262144)?;
            let pos = b.i8()?;
            let mut o = Out::id(0x0F);
            o.string(&j).i8(chat_pos112(&j, pos));
            return Ok(vec![o.0]);
        }
        if let Some(n) = same_s2c(id) {
            if id == 0x13 {
                // 사라진 엔티티는 표에서도 지움
                let mut c = Buf::new(body);
                c.varint()?;
                let n = c.varint()?;
                for _ in 0..n {
                    let e = c.varint()?;
                    self.kinds.remove(&e);
                    self.passengers.remove(&e);
                }
            }
            if id == 0x07 {
                let mut c = Buf::new(body);
                c.varint()?;
                self.sky = c.i32()? == 0;
                self.kinds.clear();
                self.passengers.clear();
            }
            let mut o = Out::id(n);
            o.bytes(b.rest());
            return Ok(vec![o.0]);
        }
        let one = |o: Out| -> io::Result<Vec<Vec<u8>>> { Ok(vec![o.0]) };
        match id {
            // S00 KeepAlive varint → jd long
            0x00 => {
                let k = b.varint()?;
                let mut o = Out::id(0x1F);
                o.i64(k as i64);
                one(o)
            }
            // S01 JoinGame: 차원 byte → int (jh)
            0x01 => {
                let eid = b.i32()?;
                let mode = b.u8()?;
                let dim = b.i8()?;
                let rest = b.rest();
                self.own_eid = eid;
                self.sky = dim == 0;
                self.kinds.clear();
                self.kinds.insert(eid, (Kind::Player, 0));
                let mut o = Out::id(0x23);
                o.i32(eid).u8(mode).i32(dim as i32).bytes(rest);
                one(o)
            }
            // S04 Equipment: short 칸 → EntityEquipmentSlot enum (vl: 0 주손 1 보조손 2 발 3 다리 4 몸 5 머리).
            // 게임 쪽은 보조손을 1.8.9 에 없는 칸 -1 로 보낸다 (1.12.2 에서만)
            0x04 => {
                let eid = b.varint()?;
                let slot = b.i16()?;
                let it = rd_slot(&mut b)?;
                let mut o = Out::id(0x3F);
                o.varint(eid).varint(match slot { 0 => 0, -1 => 1, _ => slot as i32 + 1 }).slot(it.as_ref());
                one(o)
            }
            // S08 PosLook + 텔레포트 번호 (jq)
            0x08 => {
                let (x, y, z) = (b.f64()?, b.f64()?, b.f64()?);
                let (yaw, pitch) = (b.f32()?, b.f32()?);
                let flags = b.u8()?;
                self.tp += 1;
                let mut o = Out::id(0x2F);
                o.f64(x).f64(y).f64(z).f32(yaw).f32(pitch).u8(flags).varint(self.tp);
                one(o)
            }
            // S0B Animation: 3(먹기) 은 1.12 에서 보조손 휘두르기 → 버림
            0x0B => {
                let eid = b.varint()?;
                let a = b.u8()?;
                if a == 3 {
                    return Ok(vec![]);
                }
                // 보조손 휘두르기 (v1122::hand) → 1.12.2 id 동작 3
                let a = if a == crate::v1122::hand::ANIM_SWING_OFFHAND { 3 } else { a };
                let mut o = Out::id(0x06);
                o.varint(eid).u8(a);
                one(o)
            }
            // S0C SpawnPlayer (ic): double, 든 아이템 없음, 메타 새 형식
            0x0C => {
                let eid = b.varint()?;
                let uuid = ((b.i64()? as u64 as u128) << 64) | b.i64()? as u64 as u128;
                let (x, y, z) = (b.i32()?, b.i32()?, b.i32()?);
                let (yaw, pitch) = (b.i8()?, b.i8()?);
                let _held = b.i16()?;
                let m = meta::read_189(&mut b)?;
                self.kinds.insert(eid, (Kind::Player, 0));
                let mut o = Out::id(0x05);
                o.varint(eid).uuid(uuid).f64(fix(x)).f64(fix(y)).f64(fix(z)).i8(yaw).i8(pitch);
                meta::write_1122(&mut o, &meta::convert(Kind::Player, 0, &m));
                one(o)
            }
            // S0D Collect → ks + 개수 (isrv 는 개수를 모른다 → 1)
            0x0D => {
                let (a, c) = (b.varint()?, b.varint()?);
                let mut o = Out::id(0x4B);
                o.varint(a).varint(c).varint(1);
                one(o)
            }
            // S0E SpawnObject (hx)
            0x0E => {
                let eid = b.varint()?;
                let t = b.u8()?;
                let (x, y, z) = (b.i32()?, b.i32()?, b.i32()?);
                let (pitch, yaw) = (b.i8()?, b.i8()?);
                let data = b.i32()?;
                let (vx, vy, vz) = if data > 0 { (b.i16()?, b.i16()?, b.i16()?) } else { (0, 0, 0) };
                self.kinds.insert(eid, (Kind::Obj(t, data), 0));
                // 물약(73): 1.12 는 data 0 + 메타 6 아이템 (EntityTrackerEntry 1.12 / EntityPotion aez)
                // ---- isrv12b ---- 셜커 탄 67·라마 침 68·송곳니 79: isrv 는 속도를 실으려 data 1 로 보냄 → 1.12 는 0 (os.c: hx(e, 67, 0)·hx(e, 68)·hx(e, 79))
                let data12 = if matches!(t, 73 | 67 | 68 | 79) { 0 } else { data };
                let mut o = Out::id(0x00);
                o.varint(eid).uuid(ent_uuid(eid)).u8(t).f64(fix(x)).f64(fix(y)).f64(fix(z)).i8(pitch).i8(yaw).i32(data12).i16(vx).i16(vy).i16(vz);
                let mut v = vec![o.0];
                if t == 73 {
                    let mut m = Out::id(0x3C);
                    m.varint(eid);
                    meta::write_1122(&mut m, &[(6, V12::Item(Some(Item::new(373, 1, data as i16))))]);
                    v.push(m.0);
                }
                Ok(v)
            }
            // S0F SpawnMob (ia)
            0x0F => {
                let eid = b.varint()?;
                let t = b.u8()?;
                let (x, y, z) = (b.i32()?, b.i32()?, b.i32()?);
                let (yaw, pitch, head) = (b.i8()?, b.i8()?, b.i8()?);
                let (vx, vy, vz) = (b.i16()?, b.i16()?, b.i16()?);
                let m = meta::read_189(&mut b)?;
                let sub = meta::mob_kind_1122(t, &m);
                self.kinds.insert(eid, (Kind::Mob(t), sub));
                let mut o = Out::id(0x03);
                o.varint(eid).uuid(ent_uuid(eid)).varint(sub).f64(fix(x)).f64(fix(y)).f64(fix(z)).i8(yaw).i8(pitch).i8(head).i16(vx).i16(vy).i16(vz);
                meta::write_1122(&mut o, &meta::convert(Kind::Mob(t), sub, &m));
                one(o)
            }
            // S10 Painting (ib) + UUID
            0x10 => {
                let eid = b.varint()?;
                let title = b.string(13)?;
                let (px, py, pz) = b.pos()?;
                let dir = b.u8()?;
                self.kinds.insert(eid, (Kind::Other, 0));
                let mut o = Out::id(0x04);
                o.varint(eid).uuid(ent_uuid(eid)).string(&title).pos(px, py, pz).u8(dir);
                one(o)
            }
            // S11 XPOrb (hy)
            0x11 => {
                let eid = b.varint()?;
                let (x, y, z) = (b.i32()?, b.i32()?, b.i32()?);
                let n = b.i16()?;
                self.kinds.insert(eid, (Kind::Other, 0));
                let mut o = Out::id(0x01);
                o.varint(eid).f64(fix(x)).f64(fix(y)).f64(fix(z)).i16(n);
                one(o)
            }
            // S15 RelMove / S17 RelMoveLook: byte 1/32 → short 1/4096 (×128, 정확)
            0x15 | 0x17 => {
                let eid = b.varint()?;
                let (dx, dy, dz) = (b.i8()? as i16 * 128, b.i8()? as i16 * 128, b.i8()? as i16 * 128);
                let mut o = Out::id(if id == 0x15 { 0x26 } else { 0x27 });
                o.varint(eid).i16(dx).i16(dy).i16(dz).bytes(b.rest());
                one(o)
            }
            // S18 Teleport (kt): double
            0x18 => {
                let eid = b.varint()?;
                let (x, y, z) = (b.i32()?, b.i32()?, b.i32()?);
                let mut o = Out::id(0x4C);
                o.varint(eid).f64(fix(x)).f64(fix(y)).f64(fix(z)).bytes(b.rest());
                one(o)
            }
            // S1B Attach: 끈 → ke, 탈것 → kk SetPassengers (승객 목록)
            0x1B => {
                let (e, v) = (b.i32()?, b.i32()?);
                let leash = b.u8()? != 0;
                if leash {
                    let mut o = Out::id(0x3D);
                    o.i32(e).i32(v);
                    return one(o);
                }
                let mut changed = Vec::new();
                for (veh, list) in self.passengers.iter_mut() {
                    if list.contains(&e) && *veh != v {
                        list.retain(|x| *x != e);
                        changed.push(*veh);
                    }
                }
                if v >= 0 {
                    let l = self.passengers.entry(v).or_default();
                    if !l.contains(&e) {
                        l.push(e);
                    }
                    changed.push(v);
                }
                let mut out = Vec::new();
                for veh in changed {
                    let list = self.passengers.get(&veh).cloned().unwrap_or_default();
                    let mut o = Out::id(0x43);
                    o.varint(veh).varint(list.len() as i32);
                    for p in &list {
                        o.varint(*p);
                    }
                    out.push(o.0);
                }
                self.passengers.retain(|_, l| !l.is_empty());
                Ok(out)
            }
            // S1C Metadata (kd)
            0x1C => {
                let eid = b.varint()?;
                let m = meta::read_189(&mut b)?;
                let (k, sub) = self.kinds.get(&eid).copied().unwrap_or((Kind::Other, 0));
                let v = meta::convert(k, sub, &m);
                if v.is_empty() {
                    return Ok(vec![]);
                }
                let mut o = Out::id(0x3C);
                o.varint(eid);
                meta::write_1122(&mut o, &v);
                one(o)
            }
            // S1D Effect (kw): hideParticles bool → 깃발 (비트1 입자 보임)
            0x1D => {
                let eid = b.varint()?;
                let (e, a) = (b.i8()?, b.i8()?);
                let dur = b.varint()?;
                let hide = b.bool()?;
                let mut o = Out::id(0x4F);
                o.varint(eid).i8(e).i8(a).varint(dur).u8(if hide { 0 } else { 2 });
                one(o)
            }
            0x21 => chunk::s21(&mut b, self.sky),
            0x26 => chunk::s26(&mut b),
            // S28 Effect (jf) 번호 대응
            0x28 => {
                let e = b.i32()?;
                let mut o = Out::id(0x21);
                o.i32(effect_id(e)).bytes(b.rest());
                one(o)
            }
            // S29 소리 이름 → kq 번호 (못 찾으면 ix 이름 그대로)
            0x29 => {
                let name = b.string(256)?;
                let (x, y, z) = (b.i32()?, b.i32()?, b.i32()?);
                let vol = b.f32()?;
                let pitch = b.u8()? as f32 / 63.0;
                let n = sound::name_1122(&name);
                let cat = sound::category(n.unwrap_or(&name));
                let mut o;
                match n.and_then(sound::id_of) {
                    Some(sid) => {
                        o = Out::id(0x49);
                        o.varint(sid);
                    }
                    None => {
                        o = Out::id(0x19);
                        o.string(n.unwrap_or(&name));
                    }
                }
                o.varint(cat).i32(x).i32(y).i32(z).f32(vol).f32(pitch);
                one(o)
            }
            // S2C 전역 엔티티(번개) (hz)
            0x2C => {
                let eid = b.varint()?;
                let t = b.u8()?;
                let (x, y, z) = (b.i32()?, b.i32()?, b.i32()?);
                let mut o = Out::id(0x02);
                o.varint(eid).u8(t).f64(fix(x)).f64(fix(y)).f64(fix(z));
                one(o)
            }
            // S2F SetSlot · S30 WindowItems: 아이템 형식 (물약)
            0x2F => {
                let w = b.i8()?;
                let s = b.i16()?;
                let it = rd_slot(&mut b)?;
                let mut o = Out::id(0x16);
                o.i8(w).i16(s).slot(it.as_ref());
                one(o)
            }
            0x30 => {
                let w = b.u8()?;
                let n = b.i16()?;
                let mut o = Out::id(0x14);
                o.u8(w).i16(n);
                for _ in 0..n {
                    let it = rd_slot(&mut b)?;
                    o.slot(it.as_ref());
                }
                one(o)
            }
            // S33 UpdateSign → ih 동작 9 (표지판 NBT)
            0x33 => {
                let (x, y, z) = b.pos()?;
                let mut c = crate::nbt::Compound::new();
                c.set("x", crate::nbt::Tag::Int(x));
                c.set("y", crate::nbt::Tag::Int(y));
                c.set("z", crate::nbt::Tag::Int(z));
                c.set("id", crate::nbt::Tag::Str("minecraft:sign".into()));
                for k in 1..=4 {
                    c.set(&format!("Text{k}"), crate::nbt::Tag::Str(b.string(32767)?));
                }
                let mut o = Out::id(0x09);
                o.pos(x, y, z).u8(9);
                o.bytes(&crate::nbt::write(&c));
                one(o)
            }
            // S34 Map (ji) + 추적 bool
            0x34 => {
                let mid = b.varint()?;
                let scale = b.i8()?;
                let mut o = Out::id(0x24);
                o.varint(mid).i8(scale).bool(true).bytes(b.rest());
                one(o)
            }
            // S37 Statistics: 업적 줄 빼기 (1.12 에 업적 없음)
            0x37 => {
                let n = b.varint()?;
                let mut rows = Vec::new();
                for _ in 0..n {
                    let k = b.string(32767)?;
                    let v = b.varint()?;
                    if !k.starts_with("achievement.") {
                        rows.push((k, v));
                    }
                }
                let mut o = Out::id(0x07);
                o.varint(rows.len() as i32);
                for (k, v) in rows {
                    o.string(&k).varint(v);
                }
                one(o)
            }
            // S3E Teams (kl): + 충돌 규칙 (모드 0·2)
            0x3E => {
                let name = b.string(16)?;
                let mode = b.i8()?;
                let mut o = Out::id(0x44);
                o.string(&name).i8(mode);
                if mode == 0 || mode == 2 {
                    let (d, pre, suf) = (b.string(32)?, b.string(16)?, b.string(16)?);
                    let ff = b.i8()?;
                    let vis = b.string(32)?;
                    let color = b.i8()?;
                    // ---- isrv12c ---- 1.12 서버의 scoreboard::team_packet 은 끝에 충돌 규칙(bhm.a)을 덧붙인다 — 없으면 always
                    let mut players = Vec::new();
                    if mode == 0 {
                        let n = b.varint()?;
                        for _ in 0..n {
                            players.push(b.string(40)?);
                        }
                    }
                    let coll = if b.rest_peek().is_empty() { "always".to_string() } else { b.string(32)? };
                    o.string(&d).string(&pre).string(&suf).i8(ff).string(&vis).string(&coll).i8(color);
                    if mode == 0 {
                        o.varint(players.len() as i32);
                        for p in &players {
                            o.string(p);
                        }
                    }
                }
                o.bytes(b.rest());
                one(o)
            }
            // S45 Title (kp): 1.8.9 0 제목 1 부제 2 시간 3 지우기 4 초기화 → 1.12 0 1 (2 액션바) 3 4 5
            0x45 => {
                let a = b.varint()?;
                let mut o = Out::id(0x48);
                o.varint(if a >= 2 { a + 1 } else { a }).bytes(b.rest());
                one(o)
            }
            // S46 SetCompression(놀이) · S49 UpdateEntityNBT: 1.12 에 없음
            0x46 | 0x49 => Ok(vec![]),
            RAW12 => Ok(vec![b.rest().to_vec()]),
            _ => {
                eprintln!("[isrv/1.12.2] 모르는 보내는 패킷 0x{id:02X} 버림");
                Ok(vec![])
            }
        }
    }
}

/// isrv 전용 번호 (1.8.9 에 없는 1.12 동작 — server.rs 의 1.12 갈래가 받는다)
pub mod ext {
    /// 손 바꾸기 F (lp 상태 6 → pa.a(lp) SWAP_HELD_ITEMS)
    pub const SWAP_HANDS: i32 = 0x83;
    /// 겉날개 펴기 (lq 8)
    pub const ELYTRA: i32 = 0x84;
    /// 보조손으로 블록에 쓰기 (ma 손 1)
    pub const USE_OFFHAND_BLOCK: i32 = 0x85;
    /// 보조손으로 쓰기 (mb 손 1)
    pub const USE_OFFHAND: i32 = 0x86;
    /// 보조손 휘두르기 (ly 손 1)
    pub const SWING_OFFHAND: i32 = 0x87;
    /// 탈것 자리 (ll VehicleMove: x y z double · yaw pitch float — 본문 그대로)
    pub const VEHICLE_MOVE: i32 = 0x88;
    /// 노 젓기 (lm SteerBoat: 왼쪽 · 오른쪽 bool — 본문 그대로)
    pub const STEER_BOAT: i32 = 0x89;
    /// ---- isrv12 ---- 발전 과제 화면 (0x19: 동작 varint, 0 이면 탭 키 — 본문 그대로)
    pub const ADV_TAB: i32 = 0x8A;
    /// ---- isrv12c ---- ln CPacketPlaceRecipe 0x12 (창 byte · 조합법 varint · 모두 bool)
    pub const PLACE_RECIPE: i32 = 0x8B;
    /// ---- isrv12c ---- ls CPacketRecipeInfo 0x17 (그대로)
    pub const RECIPE_INFO: i32 = 0x8C;
    /// 1.12.2 보조손 엔티티 상호작용 (0x0A UseEntity hand == 1)
    pub const USE_OFFHAND_ENTITY: i32 = 0x8D;
    /// 1.12.2 0x00 ConfirmTeleport (tp_id varint)
    pub const CONFIRM_TELEPORT: i32 = 0x8E;
    /// 1.12.2 0x15 EntityAction 6 (STOP_JUMP_WITH_HORSE)
    pub const STOP_HORSE_JUMP: i32 = 0x8F;
}

/// 클라 → 서버 고쳐 쓰기 (연결마다 하나)
#[derive(Default)]
pub struct C2s;

impl C2s {
    pub fn new() -> C2s {
        C2s
    }

    /// 1.12 본문 → isrv 가 읽는 1.8.9 본문 (None = 버림)
    pub fn inbound(&mut self, body: &[u8]) -> Option<Vec<u8>> {
        match self.inner(body) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("[isrv/1.12.2] 받은 패킷 0x{:02X} 고쳐 쓰기 실패: {e}", body.first().copied().unwrap_or(0));
                None
            }
        }
    }

    fn inner(&mut self, body: &[u8]) -> io::Result<Option<Vec<u8>>> {
        let mut b = Buf::new(body);
        let id = b.varint()?;
        let to = |n: i32, rest: &[u8]| -> io::Result<Option<Vec<u8>>> {
            let mut o = Out::id(n);
            o.bytes(rest);
            Ok(Some(o.0))
        };
        match id {
            // ky ConfirmTeleport: 텔레포트 번호를 ext 로 넘겨 teleport_pending 을 확인/해제
            0x00 => {
                let tp_id = b.varint()?;
                let mut o = Out::id(ext::CONFIRM_TELEPORT);
                o.varint(tp_id);
                Ok(Some(o.0))
            }
            // kz TabComplete: text, assumeCommand, hasPos, [pos] → C14 text, hasPos, [pos]
            0x01 => {
                let t = b.string(32767)?;
                let _cmd = b.bool()?;
                let mut o = Out::id(0x14);
                o.string(&t).bytes(b.rest());
                Ok(Some(o.0))
            }
            0x02 => to(0x01, b.rest()),
            // lb ClientStatus: 0 리스폰 1 통계 (같은 값)
            0x03 => {
                let a = b.varint()?;
                let mut o = Out::id(0x16);
                o.varint(a);
                Ok(Some(o.0))
            }
            // lc Settings: 채팅 enum varint → byte, 주손 빼기
            0x04 => {
                let loc = b.string(16)?;
                let vd = b.i8()?;
                let chat = b.varint()?;
                let colors = b.bool()?;
                let parts = b.u8()?;
                let mut o = Out::id(0x15);
                o.string(&loc).i8(vd).i8(chat as i8).bool(colors).u8(parts);
                Ok(Some(o.0))
            }
            0x05 => to(0x0F, b.rest()),
            0x06 => to(0x11, b.rest()),
            // lf ClickWindow: 모드 varint → byte, 아이템 형식
            0x07 => {
                let w = b.u8()?;
                let s = b.i16()?;
                let btn = b.u8()?;
                let act = b.i16()?;
                let mode = b.varint()?;
                let it = b.slot()?.map(|i| item::to_189(&i));
                let mut o = Out::id(0x0E);
                o.u8(w).i16(s).u8(btn).i16(act).u8(mode as u8).slot(it.as_ref());
                Ok(Some(o.0))
            }
            0x08 => to(0x0D, b.rest()),
            0x09 => to(0x17, b.rest()),
            // li UseEntity: 주손은 0x02, 보조손(hand == 1)은 ext::USE_OFFHAND_ENTITY
            0x0A => {
                let target = b.varint()?;
                let t = b.varint()?;
                let hit = if t == 2 {
                    Some((b.f32()?, b.f32()?, b.f32()?))
                } else {
                    None
                };
                let offhand = if t == 0 || t == 2 {
                    b.varint()? == 1
                } else {
                    false
                };
                let mut o = Out::id(if offhand { ext::USE_OFFHAND_ENTITY } else { 0x02 });
                o.varint(target).varint(t);
                if let Some((x, y, z)) = hit {
                    o.f32(x).f32(y).f32(z);
                }
                Ok(Some(o.0))
            }
            // lj KeepAlive long → C00 varint
            0x0B => {
                let k = b.i64()?;
                let mut o = Out::id(0x00);
                o.varint(k as i32);
                Ok(Some(o.0))
            }
            0x0C => to(0x03, b.rest()),
            0x0D => to(0x04, b.rest()),
            0x0E => to(0x06, b.rest()),
            0x0F => to(0x05, b.rest()),
            // ll VehicleMove · lm SteerBoat → ext (v1122::boat) · ---- isrv12c ---- ln PlaceRecipe → ext (container::recipe12)
            0x10 => to(ext::VEHICLE_MOVE, b.rest()),
            0x11 => to(ext::STEER_BOAT, b.rest()),
            0x12 => to(ext::PLACE_RECIPE, b.rest()),
            0x13 => to(0x13, b.rest()),
            // lp Digging: 상태 varint → byte, 6 = 손 바꾸기
            0x14 => {
                let st = b.varint()?;
                if st == 6 {
                    return Ok(Some(Out::id(ext::SWAP_HANDS).0));
                }
                let (x, y, z) = b.pos()?;
                let face = b.u8()?;
                let mut o = Out::id(0x07);
                o.u8(st as u8).pos(x, y, z).u8(face);
                Ok(Some(o.0))
            }
            // lq EntityAction: 5 말점프 시작 6 끝(ext) 7 인벤토리 8 겉날개 → 1.8.9 5 · ext · 6 · ext
            0x15 => {
                let e = b.varint()?;
                let a = b.varint()?;
                let arg = b.varint()?;
                let a8 = match a {
                    0..=5 => a,
                    6 => return Ok(Some(Out::id(ext::STOP_HORSE_JUMP).0)),
                    7 => 6,
                    8 => return Ok(Some(Out::id(ext::ELYTRA).0)),
                    _ => return Ok(None),
                };
                let mut o = Out::id(0x0B);
                o.varint(e).varint(a8).varint(arg);
                Ok(Some(o.0))
            }
            0x16 => to(0x0C, b.rest()),
            // ---- isrv12c ---- ls RecipeInfo → ext (v1122::recipe::info)
            0x17 => to(ext::RECIPE_INFO, b.rest()),
            // lt ResourcePackStatus: 해시 "" + 상태
            0x18 => {
                let r = b.varint()?;
                let mut o = Out::id(0x19);
                o.string("").varint(r);
                Ok(Some(o.0))
            }
            // ---- isrv12 ---- lu? CPacketSeenAdvancements → ext (v1122::advance::seen)
            0x19 => to(ext::ADV_TAB, b.rest()),
            0x1A => to(0x09, b.rest()),
            // lw Creative: 아이템 형식
            0x1B => {
                let s = b.i16()?;
                let it = b.slot()?.map(|i| item::to_189(&i));
                let mut o = Out::id(0x10);
                o.i16(s).slot(it.as_ref());
                Ok(Some(o.0))
            }
            // lx UpdateSign: 줄 = 그냥 글 → 1.8.9 C12 는 JSON
            0x1C => {
                let (x, y, z) = b.pos()?;
                let mut o = Out::id(0x12);
                o.pos(x, y, z);
                for _ in 0..4 {
                    let l = b.string(384)?;
                    o.string(&crate::proto::chat_json(&l));
                }
                Ok(Some(o.0))
            }
            // ly Animation: 손
            0x1D => {
                let hand = b.varint()?;
                Ok(Some(Out::id(if hand == 0 { 0x0A } else { ext::SWING_OFFHAND }).0))
            }
            0x1E => to(0x18, b.rest()),
            // ma TryUseItemOnBlock: pos, 면 varint, 손 varint, 커서 float×3 → C08 pos, 면 byte, 아이템(서버가 무시), 커서 byte×3
            0x1F => {
                let (x, y, z) = b.pos()?;
                let face = b.varint()?;
                let hand = b.varint()?;
                let (cx, cy, cz) = (b.f32()?, b.f32()?, b.f32()?);
                let mut o = Out::id(if hand == 0 { 0x08 } else { ext::USE_OFFHAND_BLOCK });
                // 1.8.9 C08 커서는 (int)(f*16) byte (lm.a(jo)/16)
                o.pos(x, y, z).u8(face as u8).slot(None).u8((cx * 16.0) as u8).u8((cy * 16.0) as u8).u8((cz * 16.0) as u8);
                Ok(Some(o.0))
            }
            // mb TryUseItem → C08 면 255 (pos -1)
            0x20 => {
                let hand = b.varint()?;
                let mut o = Out::id(if hand == 0 { 0x08 } else { ext::USE_OFFHAND });
                o.pos(-1, -1, -1).u8(255).slot(None).u8(0).u8(0).u8(0);
                Ok(Some(o.0))
            }
            _ => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(o: Out) -> Vec<u8> {
        o.0
    }

    #[test]
    fn keepalive_both_ways() {
        let mut t = S2c::playing();
        let mut o = Out::id(0x00);
        o.varint(77);
        let r = t.out(&s(o));
        assert_eq!(r, vec![{
            let mut o = Out::id(0x1F);
            o.i64(77);
            o.0
        }]);
        let mut c = C2s::new();
        let mut o = Out::id(0x0B);
        o.i64(77);
        assert_eq!(c.inbound(&o.0).unwrap(), {
            let mut o = Out::id(0x00);
            o.varint(77);
            o.0
        });
    }

    #[test]
    fn join_poslook_rel() {
        let mut t = S2c::playing();
        let mut o = Out::id(0x01);
        o.i32(5).u8(0).i8(-1).u8(2).u8(20).string("default").bool(false);
        let r = t.out(&o.0);
        let mut b = Buf::new(&r[0]);
        assert_eq!(b.varint().unwrap(), 0x23);
        assert_eq!((b.i32().unwrap(), b.u8().unwrap(), b.i32().unwrap()), (5, 0, -1));
        assert!(!t.sky, "네더: 하늘빛 없음");
        let mut o = Out::id(0x08);
        o.f64(1.0).f64(2.0).f64(3.0).f32(0.0).f32(0.0).u8(0);
        let r = t.out(&o.0);
        assert_eq!(r[0][0], 0x2F);
        assert_eq!(*r[0].last().unwrap(), 1, "첫 텔레포트 번호 1");
        let mut o = Out::id(0x15);
        o.varint(9).i8(-3).i8(1).i8(0).bool(true);
        let r = t.out(&o.0);
        let mut b = Buf::new(&r[0]);
        assert_eq!(b.varint().unwrap(), 0x26);
        assert_eq!((b.varint().unwrap(), b.i16().unwrap(), b.i16().unwrap(), b.i16().unwrap(), b.bool().unwrap()), (9, -384, 128, 0, true));
    }

    #[test]
    fn chat_pos_112() {
        assert_eq!(chat_pos112(r#"{"translate":"chat.type.text","with":["bot","hi"]}"#, 0), 0);
        assert_eq!(chat_pos112(r#"{"translate":"commands.time.query","with":["1"]}"#, 0), 1);
        assert_eq!(chat_pos112(r#"{"translate":"chat.type.announcement","with":["bot","hi"]}"#, 0), 1);
        assert_eq!(chat_pos112(r#""bot""#, 0), 1);
        assert_eq!(chat_pos112(r#"{"text":"x"}"#, 2), 2);
    }

    #[test]
    fn spawn_mob_split() {
        let mut t = S2c::playing();
        let mut o = Out::id(0x0F);
        o.varint(12).u8(51).i32(32).i32(64).i32(-32).i8(0).i8(0).i8(0).i16(0).i16(0).i16(0);
        o.u8(13).i8(1).u8(0x7F); // 스켈레톤 종류 1 = 위더
        let r = t.out(&o.0);
        let mut b = Buf::new(&r[0]);
        assert_eq!(b.varint().unwrap(), 0x03);
        assert_eq!(b.varint().unwrap(), 12);
        b.take(16).unwrap();
        assert_eq!(b.varint().unwrap(), 5, "위더 스켈레톤 1.12 번호");
        assert_eq!((b.f64().unwrap(), b.f64().unwrap(), b.f64().unwrap()), (1.0, 2.0, -1.0));
    }

    #[test]
    fn attach_to_passengers() {
        let mut t = S2c::playing();
        let mut o = Out::id(0x1B);
        o.i32(3).i32(40).u8(0);
        let r = t.out(&o.0);
        let mut b = Buf::new(&r[0]);
        assert_eq!((b.varint().unwrap(), b.varint().unwrap(), b.varint().unwrap(), b.varint().unwrap()), (0x43, 40, 1, 3));
        let mut o = Out::id(0x1B);
        o.i32(3).i32(-1).u8(0);
        let r = t.out(&o.0);
        let mut b = Buf::new(&r[0]);
        assert_eq!((b.varint().unwrap(), b.varint().unwrap(), b.varint().unwrap()), (0x43, 40, 0), "내리면 빈 목록");
    }

    #[test]
    fn sound_by_id() {
        let mut t = S2c::playing();
        let mut o = Out::id(0x29);
        o.string("random.levelup").i32(8).i32(16).i32(24).f32(0.75).u8(63);
        let r = t.out(&o.0);
        let mut b = Buf::new(&r[0]);
        assert_eq!(b.varint().unwrap(), 0x49);
        assert_eq!(b.varint().unwrap(), sound::id_of("entity.player.levelup").unwrap());
        assert_eq!(b.varint().unwrap(), 7);
        assert_eq!((b.i32().unwrap(), b.i32().unwrap(), b.i32().unwrap(), b.f32().unwrap(), b.f32().unwrap()), (8, 16, 24, 0.75, 1.0));
    }

    #[test]
    fn inbound_use_and_dig() {
        let mut c = C2s::new();
        let mut o = Out::id(0x1F);
        o.pos(1, 64, 2).varint(1).varint(0).f32(0.5).f32(1.0).f32(0.25);
        let r = c.inbound(&o.0).unwrap();
        let mut w = Out::id(0x08);
        w.pos(1, 64, 2).u8(1).slot(None).u8(8).u8(16).u8(4);
        assert_eq!(r, w.0);
        let mut o = Out::id(0x14);
        o.varint(6).pos(0, 0, 0).u8(0);
        assert_eq!(c.inbound(&o.0).unwrap(), vec![ext::SWAP_HANDS as u8, 1]);
        let mut o = Out::id(0x0A);
        o.varint(7).varint(1);
        assert_eq!(c.inbound(&o.0).unwrap(), {
            let mut w = Out::id(0x02);
            w.varint(7).varint(1);
            w.0
        });
        let mut o = Out::id(0x15);
        o.varint(1).varint(7).varint(0);
        let r = c.inbound(&o.0).unwrap();
        assert_eq!(r[1..3], [1, 6], "인벤토리 7 → 6");
    }

    #[test]
    fn inbound_vehicle_move_and_paddles() {
        let mut c = C2s::new();
        let mut o = Out::id(0x10);
        o.f64(1.5).f64(64.0).f64(-2.25).f32(90.0).f32(0.0);
        let mut w = Out::id(ext::VEHICLE_MOVE);
        w.f64(1.5).f64(64.0).f64(-2.25).f32(90.0).f32(0.0);
        assert_eq!(c.inbound(&o.0).unwrap(), w.0);
        let mut o = Out::id(0x11);
        o.bool(true).bool(false);
        let mut w = Out::id(ext::STEER_BOAT);
        w.bool(true).bool(false);
        assert_eq!(c.inbound(&o.0).unwrap(), w.0);
        // ---- isrv12c ---- ln PlaceRecipe · ls RecipeInfo → ext
        let mut o = Out::id(0x12);
        o.i8(0).varint(360).bool(true);
        let mut w = Out::id(ext::PLACE_RECIPE);
        w.i8(0).varint(360).bool(true);
        assert_eq!(c.inbound(&o.0).unwrap(), w.0);
        let mut o = Out::id(0x17);
        o.varint(1).bool(true).bool(false);
        let mut w = Out::id(ext::RECIPE_INFO);
        w.varint(1).bool(true).bool(false);
        assert_eq!(c.inbound(&o.0).unwrap(), w.0);
    }

    #[test]
    fn door_effect_ids() {
        assert_eq!(effect_id(door_fx_id(71, true, true)), 1005);
        assert_eq!(effect_id(door_fx_id(71, false, true)), 1011);
        assert_eq!(effect_id(door_fx_id(64, true, true)), 1006);
        assert_eq!(effect_id(door_fx_id(64, false, true)), 1012);
        assert_eq!(effect_id(door_fx_id(96, true, true)), 1007);
        assert_eq!(effect_id(door_fx_id(96, false, true)), 1013);
        assert_eq!(effect_id(door_fx_id(107, true, true)), 1008);
        assert_eq!(effect_id(door_fx_id(107, false, true)), 1014);
        assert_eq!(effect_id(door_fx_id(167, true, true)), 1036);
        assert_eq!(effect_id(door_fx_id(167, false, true)), 1037);
        // 1.8.9 mode keeps legacy 1003/1006
        assert_eq!(door_fx_id(71, true, false), 1003);
        assert_eq!(door_fx_id(167, false, false), 1006);
    }

    #[test]
    fn inbound_confirm_teleport_offhand_entity_and_horse_stop_jump() {
        let mut c = C2s::new();
        // 0x00 ConfirmTeleport
        let mut o = Out::id(0x00);
        o.varint(42);
        let mut w = Out::id(ext::CONFIRM_TELEPORT);
        w.varint(42);
        assert_eq!(c.inbound(&o.0).unwrap(), w.0);

        // 0x0A UseEntity hand == 1 (offhand)
        let mut o = Out::id(0x0A);
        o.varint(99).varint(0).varint(1);
        let mut w = Out::id(ext::USE_OFFHAND_ENTITY);
        w.varint(99).varint(0);
        assert_eq!(c.inbound(&o.0).unwrap(), w.0);

        // 0x15 EntityAction 6 (STOP_JUMP_WITH_HORSE)
        let mut o = Out::id(0x15);
        o.varint(1).varint(6).varint(0);
        assert_eq!(c.inbound(&o.0).unwrap(), Out::id(ext::STOP_HORSE_JUMP).0);
    }
}
