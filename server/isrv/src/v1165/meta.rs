//! 엔티티 메타데이터: 1.12.2(nb, v1122::meta 가 만든 것) → 1.16.5(uv) — 클라 src/ver/v1165/ents.rs `meta_to12` 의 정확히 반대.
//! 1.16 직렬화기 (uu 등록 순서): 0 byte 1 varint 2 float 3 string 4 글 5 선택 글 6 아이템 7 bool 8 회전 9 위치 10 선택 위치 11 방향 12 선택 uuid
//! 13 선택 블록 상태 14 NBT 15 입자 16 주민 정보 17 선택 int 18 자세.
//! 번호: Entity(aqa) 0..5 같음(이름 2 는 1.16 선택 글), 6 자세(1.14) · LivingEntity(aqm) 7..11 ← 1.12 6..10, 12 벌침·13 잠자리 새로
//! · 그 뒤(Mob 깃발 14 ← 1.12 11 …) 기본 +3 · 살아있지 않은 것 7.. ← 1.12 6.. (+1). 클래스마다 끼어든 것은 `living16`·`obj16`.

use super::item::write16;
use crate::proto::{put_varint, Buf, Item};
use std::io;

/// 엔티티 종류 (메타 번호 옮기기)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum K16 {
    Player,
    /// 1.12 몹 번호 (EntityList)
    Mob(i32),
    ArmorStand,
    /// 살아있지 않은 것 (1.16 종류 이름)
    Obj(&'static str),
}

/// 1.12 값 (v1122::meta::write_1122 가 쓰는 꼴)
#[derive(Clone, Debug, PartialEq)]
pub enum M12 {
    Byte(i8),
    VarInt(i32),
    Float(f32),
    Str(String),
    Chat(String),
    Item(Option<Item>),
    Bool(bool),
    Rot(f32, f32, f32),
    Pos(i32, i32, i32),
    OptPos(Option<(i32, i32, i32)>),
    Facing(i32),
    OptUuid(Option<u128>),
    OptState(i32),
    Nbt(Vec<u8>),
    /// ---- raid1165 ---- 1.14+ Pose (직렬화기 18) — 1.12 엔 없음, 처음 메타 기본 칸 채우기에만
    Pose(i32),
}

fn bad(m: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, m.to_string())
}

fn unpos18(v: i64) -> (i32, i32, i32) {
    ((v >> 38) as i32, ((v << 26) >> 52) as i32, ((v << 38) >> 38) as i32)
}

pub fn pos14(x: i32, y: i32, z: i32) -> i64 {
    ((x as i64 & 0x3FF_FFFF) << 38) | ((z as i64 & 0x3FF_FFFF) << 12) | (y as i64 & 0xFFF)
}

/// 1.12 메타 (번호 byte + 직렬화기 varint + 값, 255 끝)
pub fn read12(b: &mut Buf) -> io::Result<Vec<(u8, M12)>> {
    let mut v = Vec::new();
    loop {
        let i = b.u8()?;
        if i == 255 {
            return Ok(v);
        }
        let m = match b.varint()? {
            0 => M12::Byte(b.i8()?),
            1 => M12::VarInt(b.varint()?),
            2 => M12::Float(b.f32()?),
            3 => M12::Str(b.string(32767)?),
            4 => M12::Chat(b.string(32767)?),
            5 => M12::Item(b.slot()?),
            6 => M12::Bool(b.bool()?),
            7 => M12::Rot(b.f32()?, b.f32()?, b.f32()?),
            8 => {
                let (x, y, z) = unpos18(b.i64()?);
                M12::Pos(x, y, z)
            }
            9 => M12::OptPos(if b.bool()? { Some(unpos18(b.i64()?)) } else { None }),
            10 => M12::Facing(b.varint()?),
            11 => M12::OptUuid(if b.bool()? { Some(((b.i64()? as u64 as u128) << 64) | b.i64()? as u64 as u128) } else { None }),
            12 => M12::OptState(b.varint()?),
            13 => {
                let (_, n) = crate::nbt::read_net(b.rest_peek())?;
                M12::Nbt(b.take(n)?.to_vec())
            }
            t => return Err(bad(&format!("1.12 메타 직렬화기 {t}"))),
        };
        v.push((i, m));
    }
}

fn put(o: &mut Vec<u8>, i: u8, ser: i32) {
    o.push(i);
    put_varint(o, ser);
}

fn put_str(o: &mut Vec<u8>, s: &str) {
    put_varint(o, s.len() as i32);
    o.extend_from_slice(s.as_bytes());
}

/// 1.12 값 하나를 1.16 직렬화기로 (같은 뜻)
fn write_v(o: &mut Vec<u8>, i: u8, m: &M12) {
    match m {
        M12::Byte(x) => {
            put(o, i, 0);
            o.push(*x as u8);
        }
        M12::VarInt(x) => {
            put(o, i, 1);
            put_varint(o, *x);
        }
        M12::Float(x) => {
            put(o, i, 2);
            o.extend(x.to_be_bytes());
        }
        M12::Str(s) => {
            put(o, i, 3);
            put_str(o, s);
        }
        M12::Chat(s) => {
            put(o, i, 4);
            put_str(o, s);
        }
        M12::Item(it) => {
            put(o, i, 6);
            write16(o, it.as_ref());
        }
        M12::Bool(x) => {
            put(o, i, 7);
            o.push(*x as u8);
        }
        M12::Rot(a, b, c) => {
            put(o, i, 8);
            for f in [a, b, c] {
                o.extend(f.to_be_bytes());
            }
        }
        M12::Pos(x, y, z) => {
            put(o, i, 9);
            o.extend(pos14(*x, *y, *z).to_be_bytes());
        }
        M12::OptPos(p) => {
            put(o, i, 10);
            match p {
                Some((x, y, z)) => {
                    o.push(1);
                    o.extend(pos14(*x, *y, *z).to_be_bytes());
                }
                None => o.push(0),
            }
        }
        M12::Facing(f) => {
            put(o, i, 11);
            put_varint(o, *f);
        }
        M12::OptUuid(u) => {
            put(o, i, 12);
            match u {
                Some(u) => {
                    o.push(1);
                    o.extend(u.to_be_bytes());
                }
                None => o.push(0),
            }
        }
        // 1.12 Block.getStateId (id + meta<<12) → 1.16 전역 상태 (0 = 없음)
        M12::OptState(s) => {
            put(o, i, 13);
            put_varint(o, if *s == 0 { 0 } else { super::tables::state16_of_12(*s) as i32 });
        }
        M12::Nbt(n) => {
            put(o, i, 14);
            o.extend_from_slice(n);
        }
        M12::Pose(p) => {
            put(o, i, 18);
            put_varint(o, *p);
        }
    }
}

/// ---- raid1165 ---- 정품 ServerEntity.sendPairingData 는 처음에 SynchedEntityData.getAll() — **모든 칸**을 번호 차례로 싣는다.
/// isrv 1.12 사슬에 없는 칸을 정품 defineSynchedData 기본값으로 채운다 (Entity 0..6 · LivingEntity 7..13 · Mob 14 · Raider 15).
/// 몹마다의 칸(15.. 대부분)은 1.12 에서 오는 대로 (미확인: 1.12 에 없는 몹별 칸).
fn fill_defaults(k: K16, out: &mut Vec<(u8, M12)>) {
    let has = |out: &Vec<(u8, M12)>, i: u8| out.iter().any(|(j, _)| *j == i);
    let add = |out: &mut Vec<(u8, M12)>, i: u8, m: M12| {
        if !has(out, i) {
            out.push((i, m));
        }
    };
    // Entity: 깃발 0 · 공기 300 · 이름 없음 · 이름 보임 거짓 · 조용 거짓 · 중력 없음 거짓 · 자세 STANDING
    add(out, 0, M12::Byte(0));
    add(out, 1, M12::VarInt(300));
    add(out, 2, M12::Chat(String::new()));
    add(out, 3, M12::Bool(false));
    add(out, 4, M12::Bool(false));
    add(out, 5, M12::Bool(false));
    add(out, 6, M12::Pose(0));
    if matches!(k, K16::Obj(_)) {
        return;
    }
    // LivingEntity: 손 깃발 0 · 체력 1.0 (보통 1.12 에서 옴) · 효과 색 0 · 효과 은은함 거짓 · 화살 0 · 벌침 0 · 잠든 자리 없음
    add(out, 7, M12::Byte(0));
    add(out, 8, M12::Float(1.0));
    add(out, 9, M12::VarInt(0));
    add(out, 10, M12::Bool(false));
    add(out, 11, M12::VarInt(0));
    add(out, 12, M12::VarInt(0));
    add(out, 13, M12::OptPos(None));
    if let K16::Mob(n) = k {
        // Mob: 깃발 0
        add(out, 14, M12::Byte(0));
        // Raider: 축하 거짓 — 1.12 몸 습격자(소환사 34·변명자 36·환술사 37·마녀 66)는 그 칸이 없음 (약탈자·파괴수는 m16 이 씀)
        if matches!(n, 34 | 36 | 37 | 66) {
            add(out, 15, M12::Bool(false));
        }
        // 몹별 칸 중 1.12 사슬에 없는 것 (tools/raid1165/attrs.sh 정품 실측 — 그 몹 처음 메타 번호 목록):
        match n {
            // AbstractHorse 17 주인 (말 100 · 스켈레톤말 28 · 좀비말 29 · 당나귀 31 · 노새 32) · AbstractChestedHorse 18 상자
            100 | 28 | 29 => add(out, 17, M12::OptUuid(None)),
            31 | 32 => {
                add(out, 17, M12::OptUuid(None));
                add(out, 18, M12::Bool(false));
            }
            // Zombie 16 특수 종류(안 씀) · 17 드라운드 변환 중 (좀비 54 · 허스크 23 · 좀비 주민 27 · 좀비 피글린 57)
            54 | 23 | 27 | 57 => {
                add(out, 16, M12::VarInt(0));
                add(out, 17, M12::Bool(false));
            }
            // 버섯소 16 종류 "red" · 오실롯 16 믿음 · 돼지 17 부스트 시간 · 눈 골렘 15 호박 (기본 16 = 씀)
            96 => add(out, 16, M12::Str("red".into())),
            98 => add(out, 16, M12::Bool(false)),
            90 => add(out, 17, M12::VarInt(0)),
            97 => add(out, 15, M12::Byte(16)),
            // 엔더맨 17 쳐다봄 · 늑대 20 화남 남은 시간 · 주민 16 불만 횟수 (2 차 실측)
            58 => add(out, 17, M12::Bool(false)),
            95 => add(out, 20, M12::VarInt(0)),
            120 => add(out, 16, M12::VarInt(0)),
            _ => {}
        }
    }
}

fn is_zombie(k: i32) -> bool {
    matches!(k, 54 | 23 | 27 | 57)
}

/// 1.12 직업(ady 13) → 1.16 VillagerData 직업 번호(registries villager_profession: 0 none 1 armorer 2 butcher 3 cartographer 4 cleric
/// 5 farmer 6 fisherman 7 fletcher 8 leatherworker 9 librarian 10 mason 11 nitwit 12 shepherd 13 toolsmith 14 weaponsmith).
/// 정품 VillagerDataFix(ald) 는 경력까지 보지만 isrv 는 경력을 메타로 안 싣는다 → 직업의 첫 경력 (농부·사서·성직자·갑옷 대장장이·도살업자·멍청이)
fn profession16(p12: i32) -> i32 {
    match p12 {
        0 => 5,
        1 => 9,
        2 => 4,
        3 => 1,
        4 => 2,
        5 => 11,
        _ => 0,
    }
}

/// 살아있는 것의 1.12 번호 11 이상 → 1.16 (번호, 값). 기본 +3. None = 1.16 에 짝 없음
fn living16(k: K16, i: u8, m: &M12) -> Vec<(u8, M12)> {
    let K16::Mob(n) = k else { return vec![(i + 3, m.clone())] };
    match (n, i) {
        // ---- mob1165 ---- 1.16.5 몹 (서버 안 번호 200..): 23..29 = 1.16 번호 + 8
        (200.., 23..=29) => new16(n, i - 8, m),
        (200.., _) => vec![],
        // 좀비류 1.12 adt 12 아기 13 (안 씀) 14 팔 들기 · 좀비 주민 adu 15 전환 16 직업 ↔ 1.16 bej 15 아기 16 특수 17 물에 빠짐 · bek 18 전환 19 주민 정보.
        // 팔 들기는 1.16 Mob 깃발(14) 비트 4(공격 중)로 — `flags` 가 합친다
        (z, 12) if is_zombie(z) => vec![(15, m.clone())],
        (z, 13 | 14) if is_zombie(z) => vec![],
        (27, 15) => vec![(18, m.clone())],
        (27, 16) => match m {
            M12::VarInt(p) => vec![(19, M12::VarInt(*p))], // write 에서 주민 정보로 (VDATA 표시)
            _ => vec![],
        },
        // 해골류 1.12 12 팔 흔들기 — 1.16 은 Mob 깃발 공격 중 (합침)
        (51 | 5 | 6, 12) => vec![],
        // 마녀 1.12 adr 12 마시기 ↔ 1.16 beg 16 (15 = Raider 축하)
        (66, 12) => vec![(16, m.clone())],
        // 늑대 1.12 aam 13 깃발 14 주인 15 체력(꼬리) 16 조름 17 목걸이 ↔ 1.16 baz 16 17 · 18 조름 19 목걸이 (20 화남 시간)
        (95, 15) => vec![],
        (95, 16) => vec![(18, m.clone())],
        (95, 17) => vec![(19, m.clone())],
        // 오실롯: 1.14 부터 길들임 없음 (bak 16 믿음). 1.12 13 깃발 14 주인 15 종류 — 짝 없음 (미확인: 고양이로 나누기)
        (98, 13..=15) => vec![],
        // 주민 1.12 ady 13 직업 ↔ 1.16 bfj 17 주민 정보 (16 = 고개 젓기)
        (120, 13) => match m {
            M12::VarInt(p) => vec![(17, M12::VarInt(*p))],
            _ => vec![],
        },
        // 일리저 1.12 aco 12 깃발(1 공격 중) — 1.16 Mob 깃발로 (합침). 소환사·환술사 13 주문 ↔ 1.16 16
        (34 | 36 | 37, 12) => vec![],
        (34 | 37, 13) => vec![(16, m.clone())],
        // 말 1.12 abs 16 갑옷(종류) — 1.14 부터 갑옷은 장비 칸 (메타 아님)
        (100, 16) => vec![],
        _ => vec![(i + 3, m.clone())],
    }
}

/// ---- mob1165 ---- 1.16.5 몹 칸의 직렬화기: 서버는 byte 로만 싣으니 1.16 의 bool 칸은 bool 로 (byte 칸만 남김).
/// 정품 1.16.5 defineSynchedData 대조 — 판다 bal 19·20·21 · 여우 bah 17 · 고양이 bab 16(TamableAnimal 깃발) · 벌 baa 16 · 상인 라마 bbb 16(AbstractHorse 깃발) 은 byte
fn new16(n: i32, i: u8, m: &M12) -> Vec<(u8, M12)> {
    use crate::mob::m16::{from_net, N16};
    let Some(k) = from_net(n) else { return vec![] };
    // ---- mob1165 ---- 정품 대조(cmp2): 여우 18·19 · 고양이 17 · 상인 라마 17 은 OptionalUUID(12) — 서버 안엔 그 꼴이 없어 int 자리표 → 빈 UUID
    // ---- sp1165b ---- 고양이 주인(17): 서버 안은 UUID 글("" = 없음) → OptionalUUID
    if let ((N16::Cat, 17), M12::Str(u)) = ((k, i), m) {
        return vec![(i, M12::OptUuid(parse_uuid(u)))];
    }
    if matches!((k, i), (N16::Fox, 18 | 19) | (N16::Cat, 17) | (N16::TraderLlama, 17)) {
        return vec![(i, M12::OptUuid(None))];
    }
    let byte_slot = matches!((k, i), (N16::Panda, 19..=21) | (N16::Fox, 17) | (N16::Cat, 16) | (N16::Bee, 16) | (N16::TraderLlama, 16));
    match m {
        M12::Byte(b) if !byte_slot => vec![(i, M12::Bool(*b != 0))],
        _ => vec![(i, m.clone())],
    }
}

/// 살아있지 않은 것의 1.12 번호 6 이상 → 1.16. 기본 +1
fn obj16(name: &str, i: u8, m: &M12) -> Vec<(u8, M12)> {
    match (name, i) {
        // 화살 1.12 aeh 6 깃발 · afa 7 색 ↔ 1.16 bga 7 깃발 8 관통 · Arrow 9 색
        ("arrow", 7) => vec![(9, m.clone())],
        // 폭죽 1.12 aem 6 아이템 7 붙은 엔티티(varint, 0 없음) ↔ 1.16 bgf 7 아이템 8 OptionalInt (0 없음, 값+1)
        ("firework_rocket", 7) => match m {
            M12::VarInt(e) => vec![(8, M12::VarInt(if *e > 0 { e + 1 } else { 0 }))],
            _ => vec![],
        },
        // 수레 표시 블록 1.12 afe 9 (id + meta<<12) ↔ 1.16 bhl 10 (varint 전역 상태)
        (n, 9) if n.ends_with("minecart") => match m {
            M12::VarInt(s) => vec![(10, M12::VarInt(if *s == 0 { 0 } else { super::tables::state16_of_12(*s) as i32 }))],
            _ => vec![],
        },
        // 구름 1.12 9..11 입자 — 1.16 은 입자 직렬화기(15) 하나 (안 옮김, 기본 entity_effect)
        ("area_effect_cloud", 9..=11) => vec![],
        _ => vec![(i + 1, m.clone())],
    }
}

/// 1.12 메타 → 1.16 메타 바이트 (255 끝). 빈 목록이면 None (보내지 않음)
pub fn convert(k: K16, v: &[(u8, M12)]) -> Option<Vec<u8>> {
    convert_at(k, v, false)
}

/// first = 엔티티가 처음 보일 때 (AddMob·AddPlayer 와 함께, 또는 AddEntity 뒤 첫 메타) — 기본 칸을 채우고 번호 차례로
pub fn convert_at(k: K16, v: &[(u8, M12)], first: bool) -> Option<Vec<u8>> {
    let living = !matches!(k, K16::Obj(_));
    let mut out: Vec<(u8, M12)> = Vec::new();
    // Mob 깃발(1.16 14)의 공격 중 비트를 1.12 몹별 칸에서 모은다
    let mut aggressive: Option<bool> = None;
    let mut mob_flags: Option<i8> = None;
    for (i, m) in v {
        let i = *i;
        match (i, m) {
            (2, M12::Str(s)) => out.push((2, M12::Chat(if s.is_empty() { String::new() } else { crate::proto::chat_json(s) }))),
            // ---- ai165 ---- 서버 안 1.16 몹이 빌린 0x80 (mob::track, 드라운드 헤엄) → 1.16 공유 깃발 0x10 (헤엄)
            (0, M12::Byte(f)) if matches!(k, K16::Mob(200..)) => {
                let sw = f & (0x80u8 as i8) != 0;
                out.push((0, M12::Byte((f & 0x7F) | if sw { 0x10 } else { 0 })));
            }
            (0..=5, _) => out.push((i, m.clone())),
            (6..=10, _) if living => out.push((i + 1, m.clone())),
            (11, M12::Byte(f)) if matches!(k, K16::Mob(_)) => mob_flags = Some(*f),
            (14, M12::Bool(b)) if matches!(k, K16::Mob(z) if is_zombie(z)) => aggressive = Some(*b),
            (12, M12::Bool(b)) if matches!(k, K16::Mob(51 | 5 | 6)) => aggressive = Some(*b),
            (12, M12::Byte(b)) if matches!(k, K16::Mob(34 | 36 | 37)) => aggressive = Some(b & 1 != 0),
            // ---- mob1165 ---- 서버 안 30 = 공격 중 (m16::write_meta)
            (30, M12::Byte(b)) if matches!(k, K16::Mob(200..)) => aggressive = Some(*b != 0),
            (_, _) if living => out.extend(living16(k, i, m)),
            (_, _) => {
                if let K16::Obj(n) = k {
                    out.extend(obj16(n, i, m));
                }
            }
        }
    }
    if mob_flags.is_some() || aggressive.is_some() {
        let f = mob_flags.unwrap_or(0) & 3;
        out.push((14, M12::Byte(f | if aggressive == Some(true) { 4 } else { 0 })));
    }
    // v1165 와이어(1.16.5 클라)에서만 부름 — 와이어 스레드는 ver::current 가 1.8.9 라 flat::on() 을 보지 않는다
    if first {
        fill_defaults(k, &mut out);
        out.sort_by_key(|(i, _)| *i);
    }
    if out.is_empty() {
        return None;
    }
    let mut o = Vec::new();
    for (i, m) in &out {
        match (k, *i, m) {
            // 이름 (선택 글): 빈 글 = 없음
            (_, 2, M12::Chat(s)) => {
                put(&mut o, 2, 5);
                if s.is_empty() {
                    o.push(0);
                } else {
                    o.push(1);
                    put_str(&mut o, s);
                }
            }
            // 주민 정보 (16): 종류 평원 0, 직업, 레벨 1
            (K16::Mob(120), 17, M12::VarInt(p)) | (K16::Mob(27), 19, M12::VarInt(p)) => {
                put(&mut o, *i, 16);
                put_varint(&mut o, 0);
                put_varint(&mut o, profession16(*p));
                put_varint(&mut o, 1);
            }
            // 폭죽 붙은 엔티티 (선택 int 17)
            (K16::Obj("firework_rocket"), 8, M12::VarInt(e)) => {
                put(&mut o, 8, 17);
                put_varint(&mut o, *e);
            }
            _ => write_v(&mut o, *i, m),
        }
    }
    o.push(255);
    Some(o)
}

/// ---- mob1165 ---- 시험용: 1.16 메타의 (번호, 직렬화기) 목록 (mob/m16_tests.rs)
#[cfg(test)]
pub fn read16_pub(b: &[u8]) -> Vec<(u8, i32)> {
    tests::read16(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn read16(b: &[u8]) -> Vec<(u8, i32)> {
        // (번호, 직렬화기)만
        let mut v = Vec::new();
        let mut r = Buf::new(b);
        loop {
            let i = r.u8().unwrap();
            if i == 255 {
                return v;
            }
            let s = r.varint().unwrap();
            v.push((i, s));
            match s {
                0 | 7 => {
                    r.u8().unwrap();
                }
                1 => {
                    r.varint().unwrap();
                }
                2 => {
                    r.f32().unwrap();
                }
                5 => {
                    if r.bool().unwrap() {
                        r.string(32767).unwrap();
                    }
                }
                16 => {
                    r.varint().unwrap();
                    r.varint().unwrap();
                    r.varint().unwrap();
                }
                // 10 OptBlockPos (raid1165 — 13 잠든 자리)
                10 => {
                    if r.bool().unwrap() {
                        r.i64().unwrap();
                    }
                }
                // 17 OptVarInt · 18 Pose (raid1165)
                17 | 18 => {
                    r.varint().unwrap();
                }
                // ---- mob1165 ---- 글 · 위치 (돌고래 보물·거북 집)
                3 | 4 => {
                    r.string(32767).unwrap();
                }
                9 => {
                    r.i64().unwrap();
                }
                // OptionalUUID (여우·고양이·상인 라마 빈 칸 — mob1165 정품 대조)
                12 => {
                    if r.bool().unwrap() {
                        r.i64().unwrap();
                        r.i64().unwrap();
                    }
                }
                _ => panic!("시험에 없는 직렬화기 {s}"),
            }
        }
    }

    #[test]
    fn player_and_zombie() {
        // 플레이어: 0 깃발, 6 손, 7 체력, 13 스킨 → 0, 7, 8, 16
        let v = vec![(0, M12::Byte(0)), (6, M12::Byte(0)), (7, M12::Float(20.0)), (13, M12::Byte(0x7F))];
        assert_eq!(read16(&convert(K16::Player, &v).unwrap()), vec![(0, 0), (7, 0), (8, 2), (16, 0)]);
        // 좀비: 11 깃발 0, 12 아기, 14 팔 들기 → 15 아기, 14 깃발 공격 중
        let v = vec![(11, M12::Byte(0)), (12, M12::Bool(true)), (14, M12::Bool(true))];
        let b = convert(K16::Mob(54), &v).unwrap();
        assert_eq!(read16(&b), vec![(15, 7), (14, 0)]);
        assert_eq!(b[b.len() - 2], 4, "공격 중 비트");
    }

    #[test]
    fn villager_wolf_name() {
        let v = vec![(2, M12::Str("Bob".into())), (12, M12::Bool(false)), (13, M12::VarInt(1))];
        assert_eq!(read16(&convert(K16::Mob(120), &v).unwrap()), vec![(2, 5), (15, 7), (17, 16)]);
        let v = vec![(7, M12::Float(8.0)), (13, M12::Byte(4)), (15, M12::Float(8.0)), (17, M12::VarInt(14))];
        assert_eq!(read16(&convert(K16::Mob(95), &v).unwrap()), vec![(8, 2), (16, 0), (19, 1)]);
    }

    #[test]
    fn objects() {
        let v = vec![(0, M12::Byte(0)), (6, M12::Byte(1)), (7, M12::VarInt(-1))];
        assert_eq!(read16(&convert(K16::Obj("arrow"), &v).unwrap()), vec![(0, 0), (7, 0), (9, 1)]);
        let v = vec![(7, M12::VarInt(5))];
        let b = convert(K16::Obj("firework_rocket"), &v).unwrap();
        assert_eq!(read16(&b), vec![(8, 17)]);
        assert_eq!(b[2], 6, "붙은 엔티티 5 → 선택 int 6");
        // 수레 표시 블록 돌(1 + 0<<12) → 1.16 돌 1
        let v = vec![(9, M12::VarInt(1))];
        let b = convert(K16::Obj("chest_minecart"), &v).unwrap();
        assert_eq!(b, vec![10, 1, 1, 255]);
    }

    #[test]
    fn pos_formats() {
        let p18 = ((5i64 & 0x3FF_FFFF) << 38) | ((70i64 & 0xFFF) << 26) | (-3i64 & 0x3FF_FFFF);
        assert_eq!(unpos18(p18), (5, 70, -3));
        let p = pos14(5, 70, -3);
        assert_eq!((p >> 38, p & 0xFFF, (p << 26) >> 38), (5, 70, -3));
    }
}

/// ---- sp1165b ---- "xxxxxxxx-xxxx-…" → u128 ("" 이나 잘못된 글 = None)
fn parse_uuid(s: &str) -> Option<u128> {
    let h: String = s.chars().filter(|c| *c != '-').collect();
    (h.len() == 32).then(|| u128::from_str_radix(&h, 16).ok()).flatten()
}
