//! 엔티티 메타데이터: 1.8.9 DataWatcher(pz) 형식 → 1.12.2 EntityDataManager(nb) 형식.
//! 1.8.9: `(종류<<5 | 번호)` byte + 값, 0x7F 끝 (종류 0 byte 1 short 2 int 3 float 4 string 5 slot 6 pos 7 rotation).
//! 1.12: 번호 byte + 직렬화기 varint + 값, 0xFF 끝 (na: 0 byte 1 varint 2 float 3 string 4 chat 5 item 6 bool 7 rotation
//! 8 pos 9 opt pos 10 facing 11 opt uuid 12 opt blockstate 13 nbt — 클라 레인 대조).
//! 번호는 정품 1.12.2 서버의 `nb.a(클래스, 직렬화기)` 등록 순서 (vg 0..5 · vp 6..10 · aed 11..16 · EntityLiving 11 ·
//! EntityAgeable 12 · 몹별 — docs/lanes/isrv-v1122.md §5). 1.8.9 쪽은 isrv 가 보내는 번호 (pk·pr·wn·몹별, 정품 1.8.9 pz 등록).
//! 옮기지 못하는 번호는 버린다 (1.12 기본값으로 보임 — 미확인).

use crate::proto::{Buf, Item, Out};
use std::io;

#[derive(Clone, Debug, PartialEq)]
pub enum V8 {
    Byte(i8),
    Short(i16),
    Int(i32),
    Float(f32),
    Str(String),
    Slot(Option<Item>),
    Pos(i32, i32, i32),
    Rot(f32, f32, f32),
}

#[derive(Clone, Debug, PartialEq)]
pub enum V12 {
    Byte(i8),
    VarInt(i32),
    Float(f32),
    Str(String),
    Item(Option<Item>),
    Bool(bool),
    Rot(f32, f32, f32),
    Pos(i32, i32, i32),
    OptUuid(Option<u128>),
    /// 0 = 없음 (na 12: varint 상태 번호, 0 이면 Optional.absent)
    OptState(i32),
    /// ---- isrv12b ---- na.k Optional<BlockPos> (9) · na.l EnumFacing (10)
    OptPos(Option<(i32, i32, i32)>),
    Facing(i32),
}

/// 연결이 기억하는 엔티티 종류 (메타 번호는 종류마다 다르다)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Player,
    /// 1.8.9 SpawnMob 종류
    Mob(u8),
    /// SpawnObject 종류 (data)
    Obj(u8, i32),
    Other,
}

pub fn read_189(b: &mut Buf) -> io::Result<Vec<(u8, V8)>> {
    let mut v = Vec::new();
    loop {
        let k = b.u8()?;
        if k == 0x7F {
            return Ok(v);
        }
        let (t, i) = (k >> 5, k & 31);
        let val = match t {
            0 => V8::Byte(b.i8()?),
            1 => V8::Short(b.i16()?),
            2 => V8::Int(b.i32()?),
            3 => V8::Float(b.f32()?),
            4 => V8::Str(b.string(32767)?),
            5 => V8::Slot(b.slot()?),
            6 => V8::Pos(b.i32()?, b.i32()?, b.i32()?),
            _ => V8::Rot(b.f32()?, b.f32()?, b.f32()?),
        };
        v.push((i, val));
    }
}

pub fn write_1122(o: &mut Out, v: &[(u8, V12)]) {
    for (i, val) in v {
        o.u8(*i);
        match val {
            V12::Byte(x) => {
                o.varint(0).i8(*x);
            }
            V12::VarInt(x) => {
                o.varint(1).varint(*x);
            }
            V12::Float(x) => {
                o.varint(2).f32(*x);
            }
            V12::Str(s) => {
                o.varint(3).string(s);
            }
            V12::Item(it) => {
                let it = it.as_ref().map(super::item::to_1122);
                o.varint(5).slot(it.as_ref());
            }
            V12::Bool(x) => {
                o.varint(6).bool(*x);
            }
            V12::Rot(a, b, c) => {
                o.varint(7).f32(*a).f32(*b).f32(*c);
            }
            V12::Pos(x, y, z) => {
                o.varint(8).pos(*x, *y, *z);
            }
            V12::OptUuid(u) => {
                o.varint(11).bool(u.is_some());
                if let Some(u) = u {
                    o.uuid(*u);
                }
            }
            V12::OptState(s) => {
                o.varint(12).varint(*s);
            }
            V12::OptPos(p) => {
                o.varint(9).bool(p.is_some());
                if let Some((x, y, z)) = p {
                    o.pos(*x, *y, *z);
                }
            }
            V12::Facing(f) => {
                o.varint(10).varint(*f);
            }
        }
    }
    o.u8(0xFF);
}

fn int(v: &V8) -> i32 {
    match v {
        V8::Byte(x) => *x as i32,
        V8::Short(x) => *x as i32,
        V8::Int(x) => *x,
        V8::Float(x) => *x as i32,
        _ => 0,
    }
}
fn float(v: &V8) -> f32 {
    match v {
        V8::Float(x) => *x,
        o => int(o) as f32,
    }
}

/// "8-4-4-4-12" 꼴 UUID 글 → 수 (1.8.9 늑대·오셀롯·말 주인은 글)
fn parse_uuid(s: &str) -> Option<u128> {
    let h: String = s.chars().filter(|c| *c != '-').collect();
    (h.len() == 32).then(|| u128::from_str_radix(&h, 16).ok()).flatten()
}

fn living(k: Kind) -> bool {
    matches!(k, Kind::Player | Kind::Mob(_) | Kind::Obj(78, _))
}

/// 1.8.9 EntityAgeable 몹 (ph): 돼지·양·소·닭·늑대·버섯소·오셀롯·말·토끼·주민
fn ageable(m: u8) -> bool {
    matches!(m, 90 | 91 | 92 | 93 | 95 | 96 | 98 | 100 | 101 | 120 | 102 | 103 | 105)
}

/// 1.11 에서 따로 떨어진 종류 (1.12 SpawnMob 번호). 1.8.9 변종 메타로 고른다:
/// 스켈레톤 13 = 1 위더 → 5, 좀비 13 = 1 주민 → 27, 말 19 = 1 당나귀 31 / 2 노새 32 / 3 좀비 29 / 4 스켈레톤 28,
/// 가디언 16 비트 4(엘더) → 4. (vi EntityList 1.12.2 등록 — 클라 레인 tables::mob_kind_189 의 반대)
pub fn mob_kind_1122(m: u8, meta: &[(u8, V8)]) -> i32 {
    let get = |i: u8| meta.iter().find(|(x, _)| *x == i).map(|(_, v)| int(v)).unwrap_or(0);
    match m {
        51 if get(13) == 1 => 5,
        // ---- isrv12 ---- 1.12 스트레이 6 · 허스크 23 (isrv 몹이 13 = 2 로 표시)
        51 if get(13) == 2 => 6,
        54 if get(13) == 1 => 27,
        54 if get(13) == 2 => 23,
        100 => match get(19) {
            1 => 31,
            2 => 32,
            3 => 29,
            4 => 28,
            _ => 100,
        },
        68 if get(16) & 4 != 0 => 4,
        _ => m as i32,
    }
}

/// 1.8.9 메타 목록 → 1.12 메타 목록. kind 의 Mob 은 1.8.9 종류, sub 는 1.12 종류(갈라진 몹 구분용)
pub fn convert(kind: Kind, sub: i32, v: &[(u8, V8)]) -> Vec<(u8, V12)> {
    let mut out = Vec::new();
    let mut ender_block: Option<(i32, i32)> = None;
    for (i, val) in v {
        let i = *i;
        // vg (Entity)
        match i {
            0 => {
                let mut f = int(val) as i8;
                if living(kind) {
                    // 1.8.9 깃발 0x10 (먹기·막기·활 당기기) → 1.12 손 상태 (vp 6, 비트 1 = 사용 중)
                    // 비트 2 (보조손) 는 isrv 가 빌린 0x40 (player_env::flags) 에서 — 정품 vp.c(int, boolean) 2 = OFF_HAND
                    let hand = if f & 0x10 != 0 { 1 | if f & 0x40 != 0 { 2 } else { 0 } } else { 0 };
                    out.push((6, V12::Byte(hand)));
                    // 빌린 0x04 (발광 — player_env::flags·mob::track) → 1.12 vg 깃발 비트 6 (0x40)
                    let glow = f & 0x04 != 0;
                    f &= !0x54;
                    if glow {
                        f |= 0x40;
                    }
                }
                out.push((0, V12::Byte(f)));
                continue;
            }
            1 => {
                out.push((1, V12::VarInt(int(val))));
                continue;
            }
            2 => {
                if let V8::Str(s) = val {
                    out.push((2, V12::Str(s.clone())));
                }
                continue;
            }
            3 | 4 => {
                out.push((i, V12::Bool(int(val) != 0)));
                continue;
            }
            _ => {}
        }
        // vp (EntityLivingBase)
        if living(kind) {
            match i {
                6 => {
                    out.push((7, V12::Float(float(val))));
                    continue;
                }
                7 => {
                    out.push((8, V12::VarInt(int(val))));
                    continue;
                }
                8 => {
                    out.push((9, V12::Bool(int(val) != 0)));
                    continue;
                }
                9 => {
                    out.push((10, V12::VarInt(int(val))));
                    continue;
                }
                _ => {}
            }
        }
        let r: Option<(u8, V12)> = match kind {
            // aed: 11 흡수 · 12 점수 · 13 스킨 · 14 주손 ← wn 17 · 18 · 10 (16 망토 깃발은 1.12 에 없음)
            Kind::Player => match i {
                10 => Some((13, V12::Byte(int(val) as i8))),
                17 => Some((11, V12::Float(float(val)))),
                18 => Some((12, V12::VarInt(int(val)))),
                _ => None,
            },
            // abz (갑옷 거치대): 11 깃발 · 12..17 회전 ← 1.8.9 10 · 11..16
            Kind::Obj(78, _) => match (i, val) {
                (10, _) => Some((11, V12::Byte(int(val) as i8))),
                (11..=16, V8::Rot(a, b, c)) => Some((i + 1, V12::Rot(*a, *b, *c))),
                _ => None,
            },
            Kind::Obj(t, data) => match (t, i) {
                (2, 10) => slot(val).map(|s| (6, V12::Item(s))),         // acl 아이템
                (71, 8) => slot(val).map(|s| (6, V12::Item(s))),         // acb 액자 아이템
                (71, 9) => Some((7, V12::VarInt(int(val)))),             // acb 회전
                (60 | 91 | 94, 16) => Some((6, V12::Byte(int(val) as i8))), // aeh 치명 화살 (91 = ---- fix12s-mob ---- aeu 분광 · 94 = ---- bug1165 ---- 삼지창)
                // ---- bug1165 ---- 삼지창(서버 안 94) 충성 23 · 반짝임 24 → 1.12 자리 8·9 (1.16 bgy 9 byte · 10 bool — v1165 obj16 이 +1)
                (94, 23) => Some((8, V12::Byte(int(val) as i8))),
                (94, 24) => Some((9, V12::Bool(int(val) != 0))),
                // ---- bug1165 ---- 쇠뇌 폭죽 shotAtAngle (서버 안 76·9) → 1.12 자리 8 (1.16 bgf 9 bool)
                (76, 9) => Some((8, V12::Bool(int(val) != 0))),
                // ---- ely165 ---- 붙은 엔티티 (서버 안 76·10 int) → 1.12 aem 7 BOOSTED_ENTITY_ID (VarInt, 0 없음)
                (76, 10) => Some((7, V12::VarInt(int(val)))),
                (60, 17) => Some((7, V12::VarInt(int(val)))),            // ---- fix12s-mob ---- afa.f 물약 색
                (76, 8) => slot(val).map(|s| (6, V12::Item(s))),         // aem 폭죽
                (66, 10) => Some((6, V12::Bool(int(val) != 0))),         // 위더 해골 무적
                // ---- fix12s-content ---- abc 엔드 수정: 6 BeamTarget · 7 ShowBottom (isrv 안 번호 end.rs crystal_meta12)
                (51, 9) => match val {
                    V8::Pos(x, y, z) => Some((6, V12::OptPos(Some((*x, *y, *z))))),
                    _ => None,
                },
                (51, 11) => Some((6, V12::OptPos(None))),
                (51, 10) => Some((7, V12::Bool(int(val) != 0))),
                // ---- fix12s-content ---- ve 남는 구름 6 반지름 · 7 색 · 8 기다림 · 9 입자 (isrv 안 16..19, v1122::cloud)
                (3, 16) => Some((6, V12::Float(float(val)))),
                (3, 17) => Some((7, V12::VarInt(int(val)))),
                (3, 18) => Some((8, V12::Bool(int(val) != 0))),
                (3, 19) => Some((9, V12::VarInt(int(val)))),
                // aez 물약 아이템 (isrv 안 10 — 잔류 물약 441 은 S0E data 로 못 실음)
                (73, 10) => slot(val).map(|s| (6, V12::Item(s))),
                // afe 수레: 6 흔들림 · 7 방향 · 8 피해 · 9 블록 · 10 높이 · 11 블록 보임 ← 17..22
                (10, 17) | (10, 18) | (10, 20) | (10, 21) => Some((i - 11, V12::VarInt(int(val)))),
                (10, 19) => Some((8, V12::Float(float(val)))),
                (10, 22) => Some((11, V12::Bool(int(val) != 0))),
                (10, 16) if data == 2 => Some((12, V12::Bool(int(val) != 0))), // 화로 수레 켜짐
                // afd 보트: 6 맞은 시간 · 7 방향 · 8 피해 ← 17 · 18 · 19
                (1, 17) | (1, 18) => Some((i - 11, V12::VarInt(int(val)))),
                (1, 19) => Some((8, V12::Float(float(val)))),
                // v1122::boat 노 (isrv 안 번호 20·21 → afd 10·11 bool)
                (1, 20) | (1, 21) => Some((i - 10, V12::Bool(int(val) != 0))),
                // ---- fix12s-content ---- afd 9 보트 종류 (isrv 안 번호 22, boat::META_KIND)
                (1, 22) => Some((9, V12::VarInt(int(val)))),
                _ => None,
            },
            Kind::Mob(m) => match (m, i) {
                (_, 15) => Some((11, V12::Byte((int(val) != 0) as i8))), // EntityLiving AI 끔 (비트 0)
                (54 | 57, 12) => Some((12, V12::Bool(int(val) != 0))), // adt 아기
                (54, 14) if sub == 27 => Some((15, V12::Bool(int(val) != 0))), // 좀비 주민 바뀌는 중
                (54, 16) if sub == 27 => Some((16, V12::VarInt(int(val)))), // adu 직업 (dp() = max(값 % 6, 0))
                (50, 16) => Some((12, V12::VarInt(int(val)))), // acs 상태
                (63, 16) => Some((12, V12::VarInt(int(val)))), // ---- fix12s-content ---- abd 단계 (v1122::dragon12)
                (50, 17) | (50, 18) => Some((i - 4, V12::Bool(int(val) != 0))), // 13 전기 · 14 불붙음
                (52 | 59 | 61 | 65 | 99, 16) => Some((12, V12::Byte(int(val) as i8))), // 거미 오르기·블레이즈 불·박쥐 매달림·골렘
                (55 | 62, 16) => Some((12, V12::VarInt(int(val)))), // adl 크기
                (56, 16) => Some((12, V12::Bool(int(val) != 0))), // 가스트 공격
                (58, 16) => {
                    ender_block = Some((int(val), ender_block.map(|e| e.1).unwrap_or(0)));
                    None
                }
                (58, 17) => {
                    ender_block = Some((ender_block.map(|e| e.0).unwrap_or(0), int(val)));
                    None
                }
                (58, 18) => Some((13, V12::Bool(int(val) != 0))), // acu 비명
                (64, 17..=19) => Some((i - 5, V12::VarInt(int(val)))), // abx 대상 3
                (64, 20) => Some((15, V12::VarInt(int(val)))), // abx 무적 시간
                (66, 21) => Some((12, V12::Bool(int(val) != 0))), // 마녀 마시는 중
                (68, 16) => Some((12, V12::Bool(int(val) & 2 != 0))), // ada 움직임 (1.8.9 깃발 비트 2)
                (68, 17) => Some((13, V12::VarInt(int(val)))), // ada 대상
                (90, 16) => Some((13, V12::Bool(int(val) != 0))), // aad 안장
                (91, 16) => Some((13, V12::Byte(int(val) as i8))), // aag 털
                (95 | 98, 16) => Some((13, V12::Byte(int(val) as i8))), // wb 길들임 깃발
                (95 | 98, 17) => match val {
                    V8::Str(s) => Some((14, V12::OptUuid(parse_uuid(s)))),
                    _ => None,
                },
                (95, 18) => Some((15, V12::Float(float(val)))), // aam 피해(꼬리)
                (95, 19) => Some((16, V12::Bool(int(val) != 0))), // 조르기
                (95, 20) => Some((17, V12::VarInt(int(val)))), // 목줄 색
                (98, 18) => Some((15, V12::VarInt(int(val)))), // 오셀롯 무늬
                (100, 16) => Some((13, V12::Byte(int(val) as i8))), // aao 깃발
                (100, 21) => match val {
                    V8::Str(s) => Some((14, V12::OptUuid(parse_uuid(s)))),
                    _ => None,
                },
                (100, 20) if sub == 100 => Some((15, V12::VarInt(int(val)))), // 말 무늬
                (100, 22) if sub == 100 => Some((16, V12::VarInt(int(val)))), // 말 갑옷
                (101, 18) => Some((13, V12::VarInt(int(val)))), // 토끼 종류
                (120, 16) => Some((13, V12::VarInt(int(val)))), // ady 직업
                // ---- isrv12b ---- 1.12 몹 (isrv 번호는 mob/m12.rs write_meta)
                // adi 셜커: 12 붙은 면 · 13 붙은 칸 · 14 Peek · 15 색
                (69, 16) => Some((12, V12::Facing(int(val)))),
                (69, 17) => match val {
                    V8::Pos(x, y, z) => Some((13, V12::OptPos(Some((*x, *y, *z))))),
                    _ => None,
                },
                (69, 18) | (69, 19) => Some((i - 4, V12::Byte(int(val) as i8))),
                (102, 16) => Some((13, V12::Bool(int(val) != 0))), // aae 서기
                // aas 라마: aao 13 깃발 · 14 주인 · aan 15 상자 · aas 16 세기 · 17 깔개 · 18 변종
                (103, 16) => Some((13, V12::Byte(int(val) as i8))),
                (103 | 105, 17) => match val {
                    V8::Str(s) => Some((14, V12::OptUuid(parse_uuid(s)))),
                    _ => None,
                },
                (103, 18) => Some((15, V12::Bool(int(val) != 0))),
                (103, 19..=21) => Some((i - 3, V12::VarInt(int(val)))),
                (105, 16) => Some((13, V12::Byte(int(val) as i8))), // wb 길들임 깃발
                (105, 18) => Some((15, V12::VarInt(int(val)))),     // aac 변종
                (34..=37, 16) => Some((12, V12::Byte(int(val) as i8))), // aco 깃발 · adp 깃발
                (34 | 37, 17) => Some((13, V12::Byte(int(val) as i8))), // adm 주문
                (m, 12) if ageable(m) => Some((12, V12::Bool(int(val) < 0))), // EntityAgeable 아기
                // ---- rest165 ---- 1.16 월드 좀비·좀비 피글린 aqn.s setAggressive (서버 안 30, mob::track) → 1.12 팔 들기 14 → v1165::meta 가 깃발 14 의 0x04 로
                (54 | 57, 30) => Some((14, V12::Bool(int(val) != 0))),
                // ---- mob1165 ---- 1.16.5 몹 (서버 안 번호 200..) 의 23..30 = 1.16 번호 + 8 — 번호·값 그대로 넘기고 v1165::meta 가 풂
                (200..=255, 23..=30) => match val {
                    V8::Byte(x) => Some((i, V12::Byte(*x))),
                    V8::Int(x) => Some((i, V12::VarInt(*x))),
                    V8::Float(x) => Some((i, V12::Float(*x))),
                    V8::Str(x) => Some((i, V12::Str(x.clone()))),
                    V8::Pos(x, y, z) => Some((i, V12::Pos(*x, *y, *z))),
                    _ => None,
                },
                _ => None,
            },
            Kind::Other => None,
        };
        if let Some(r) = r {
            out.push(r);
        }
    }
    if let Some((id, data)) = ender_block {
        // acu 12: Optional<IBlockState> — 1.8.9 16 블록 번호 + 17 메타
        out.push((12, V12::OptState(if id == 0 { 0 } else { id << 4 | (data & 15) })));
    }
    out
}

fn slot(v: &V8) -> Option<Option<Item>> {
    match v {
        V8::Slot(s) => Some(s.clone()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn player_meta() {
        let v = vec![(0, V8::Byte(0x10 | 0x08)), (1, V8::Short(300)), (6, V8::Float(18.0)), (10, V8::Byte(0x7F)), (17, V8::Float(4.0)), (18, V8::Int(5))];
        let r = convert(Kind::Player, 0, &v);
        assert!(r.contains(&(6, V12::Byte(1))), "사용 중 → 손 상태");
        assert!(r.contains(&(0, V12::Byte(0x08))));
        assert!(r.contains(&(1, V12::VarInt(300))));
        assert!(r.contains(&(7, V12::Float(18.0))));
        assert!(r.contains(&(13, V12::Byte(0x7F))));
        assert!(r.contains(&(11, V12::Float(4.0))));
        assert!(r.contains(&(12, V12::VarInt(5))));
        // 보조손으로 쓰는 중 (isrv 가 빌린 0x40) → 손 상태 1|2, 0x40·0x10 은 1.12 플래그에서 지움
        let r = convert(Kind::Player, 0, &[(0, V8::Byte(0x10 | 0x40 | 0x02))]);
        assert!(r.contains(&(6, V12::Byte(3))), "{r:?}");
        assert!(r.contains(&(0, V12::Byte(0x02))), "{r:?}");
        // 발광 (빌린 0x04) → 1.12 0x40, 보조손 비트와 섞여도
        let r = convert(Kind::Player, 0, &[(0, V8::Byte(0x04 | 0x01))]);
        assert!(r.contains(&(0, V12::Byte(0x41))), "{r:?}");
        let r = convert(Kind::Mob(50), 0, &[(0, V8::Byte(0x04 | 0x10 | 0x40))]);
        assert!(r.contains(&(0, V12::Byte(0x40))) && r.contains(&(6, V12::Byte(3))), "{r:?}");
    }

    #[test]
    fn split_kinds_and_mobs() {
        assert_eq!(mob_kind_1122(51, &[(13, V8::Byte(1))]), 5);
        assert_eq!(mob_kind_1122(51, &[(13, V8::Byte(0))]), 51);
        assert_eq!(mob_kind_1122(54, &[(13, V8::Byte(1))]), 27);
        assert_eq!(mob_kind_1122(100, &[(19, V8::Byte(2))]), 32);
        assert_eq!(mob_kind_1122(68, &[(16, V8::Int(4))]), 4);
        let r = convert(Kind::Mob(50), 50, &[(16, V8::Byte(1)), (17, V8::Byte(1))]);
        assert_eq!(r, vec![(12, V12::VarInt(1)), (13, V12::Bool(true))]);
        let r = convert(Kind::Mob(58), 58, &[(16, V8::Short(2)), (17, V8::Byte(0)), (18, V8::Byte(0))]);
        assert!(r.contains(&(12, V12::OptState(32))));
        let r = convert(Kind::Mob(92), 92, &[(12, V8::Byte(-1))]);
        assert_eq!(r, vec![(12, V12::Bool(true))]);
    }

    #[test]
    fn roundtrip_bytes() {
        let mut o = Out::id(0x1C);
        o.varint(5);
        o.u8(0).i8(2).u8((3 << 5) | 6).f32(20.0).u8(0x7F);
        let mut b = Buf::new(&o.0);
        b.varint().unwrap();
        b.varint().unwrap();
        let v = read_189(&mut b).unwrap();
        let mut w = Out::id(0x3C);
        write_1122(&mut w, &convert(Kind::Mob(54), 54, &v));
        // 6 손 상태 byte, 0 깃발, 7 체력 float, 끝
        assert_eq!(w.0, vec![0x3C, 6, 0, 0, 0, 0, 2, 7, 2, 0x41, 0xA0, 0, 0, 0xFF]);
    }
}
