//! 청크: 1.8.9 S21(go)·S26(MapChunkBulk) 본문 → 1.16.5 LightUpdate(pw, 0x23) + LevelChunk(pt, 0x20) / ForgetLevelChunk(pp, 0x1C).
//! 정품 1.16.5 (클라 레인 docs/lanes/v1165.md §2 표):
//! - pt.a(nf): int x, int z, bool 전체, varint 마스크, NBT 높이맵, [전체면 varint 1024 + varint 바이옴 ×1024], varint 길이, 섹션들, varint 타일 수(0)
//! - 섹션 cgi.b(nf): short 블록 수(공기 아님) + 상태 컨테이너 cgo.b(nf): byte 비트, 팔레트(≤8 비트: varint 개수 + varint 상태들 / 전역: 없음), varint long 수, long 들
//!   팔레트 고르기 cgo.b(int): ≤4 → 4 선형(cgk), ≤8 해시(cgf), 그 밖 전역(cge, 비트 = log2 올림(17112) = 15)
//! - 비트 배열 aer BitStorage: 값이 long 경계를 **넘지 않는다** (long 하나에 64/비트 개, 위 남는 비트 버림)
//! - 빛 pw.a(nf): varint x, varint z, bool 가장자리 믿음, varint 하늘 마스크, varint 블록 마스크, varint 빈 하늘, varint 빈 블록 (18비트, 비트 0 = y −1 층),
//!   배열마다 varint 2048 + 2048 바이트. 정품 서버는 빛을 청크보다 먼저 보낸다 (ChunkMap.playerLoadedChunk: 빛 → 청크).
//! - 높이맵: 클라에 보내는 둘 MOTION_BLOCKING·WORLD_SURFACE (aer 9비트 ×256 = long 37개). 값 = 맨 위 그런 블록 y + 1 (s1165b)
//! 바이옴: 1.8 은 열(x,z)마다 한 칸 → 1.16 4×4×4 칸 (번호 y 층마다 같음). 표본은 정품 ahc ChunkBiomeFix 대로 칸 가운데 (x4*4+2, z4*4+2) 열.
//! 번호는 1.8 과 같다(정품 1.16 동적 레지스트리가 옛 번호 유지).

use super::tables::state16;
use crate::proto::{put_varint, Buf, Out};
use std::io;

pub const GLOBAL_BITS: u32 = 15;

fn bad(m: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, m.to_string())
}

/// aer BitStorage (경계 안 넘음): 길이 = ceil(n / (64/bits))
pub fn pack(bits: u32, n: usize, vals: impl Iterator<Item = u64>) -> Vec<u64> {
    let per = (64 / bits) as usize;
    let mut v = vec![0u64; n.div_ceil(per)];
    let mask = (1u64 << bits) - 1;
    for (i, x) in vals.enumerate() {
        v[i / per] |= (x & mask) << ((i % per) as u32 * bits);
    }
    v
}

pub fn unpack(bits: u32, v: &[u64], i: usize) -> u64 {
    let per = (64 / bits) as usize;
    (v[i / per] >> ((i % per) as u32 * bits)) & ((1u64 << bits) - 1)
}

/// 섹션 하나 (1.8 `id<<4|meta` 4096개, 색인 y<<8|z<<4|x — 1.16 cgo.b(x,y,z) 와 같은 순서) → cgi.b(nf) 바이트
pub fn write_section(out: &mut Vec<u8>, blocks: &[u16]) {
    write_states(out, blocks.iter().map(|&b| state16(b)).collect());
}

/// ---- gui1165 ---- 1.8/1.12 나무·철 문 (64·71·193..197)
pub fn is_door(st: u16) -> bool {
    matches!(st >> 4, 64 | 71 | 193..=197)
}

/// ---- gui1165 ---- 문 위칸 (메타 8|경첩|전원) 의 1.16 상태 — 정품 1.13 ChunkPalettedStorageFix 의 문 고치기: 위칸은 아래칸의 facing·open 을
/// 받고 half=upper, hinge·powered 는 위칸 제 것. 아래칸이 같은 문이 아니면 None (BlockStateData 표 기본값 그대로)
pub fn door_upper(upper: u16, lower: u16) -> Option<u32> {
    if !is_door(upper) || upper & 8 == 0 || lower >> 4 != upper >> 4 || lower & 8 != 0 {
        return None;
    }
    let (name, lp) = crate::flat::props_of(state16(lower))?;
    let props: Vec<(String, String)> = lp
        .into_iter()
        .map(|(k, v)| {
            let v = match k {
                "half" => "upper",
                "hinge" => if upper & 1 != 0 { "right" } else { "left" },
                "powered" => if upper & 2 != 0 { "true" } else { "false" },
                _ => v,
            };
            (k.to_string(), v.to_string())
        })
        .collect();
    crate::flat::state_of(name, &props)
}

fn write_states(out: &mut Vec<u8>, states: Vec<u32>) {
    let count = states.iter().filter(|&&s| s != 0).count();
    out.extend_from_slice(&(count as i16).to_be_bytes());
    // 팔레트: 공기 먼저 (cgo 는 처음에 기본값 공기를 팔레트에 넣는다)
    let mut pal: Vec<u32> = vec![0];
    let mut seen = std::collections::HashMap::new();
    seen.insert(0u32, 0u32);
    let idx: Vec<u32> = states
        .iter()
        .map(|&s| {
            *seen.entry(s).or_insert_with(|| {
                pal.push(s);
                (pal.len() - 1) as u32
            })
        })
        .collect();
    let need = (u32::BITS - (pal.len() as u32 - 1).leading_zeros()).max(1);
    let (bits, global) = if need <= 4 {
        (4, false)
    } else if need <= 8 {
        (need, false)
    } else {
        // ---- content1165 ---- 모드 v5 상태(17112..)가 15 비트를 넘는 섹션만 16 비트 (v5map::global_bits — 우리 클라는 보낸 비트 수를 읽는다)
        (super::v5map::global_bits(states.iter().copied().max().unwrap_or(0)).max(GLOBAL_BITS), true)
    };
    out.push(bits as u8);
    if !global {
        put_varint(out, pal.len() as i32);
        for &s in &pal {
            put_varint(out, s as i32);
        }
    }
    let longs = pack(bits, 4096, (0..4096).map(|i| if global { states[i] as u64 } else { idx[i] as u64 }));
    put_varint(out, longs.len() as i32);
    for l in longs {
        out.extend_from_slice(&l.to_be_bytes());
    }
}

/// 높이맵 뿌리 compound (isrv nbt 에 long 배열 형(12)이 없어 손으로). 정품 pt 생성자: chn$a 중 클라에 보내는 것
/// (WORLD_SURFACE·MOTION_BLOCKING) 을 CompoundTag(HashMap) 에 — 실제 정품 바이트 순서는 MOTION_BLOCKING 먼저 (s1165b 덤프로 확인)
fn heightmap_nbt(mb: &[u64], ws: &[u64]) -> Vec<u8> {
    let mut o = vec![10u8, 0, 0];
    for (k, h) in [(&b"MOTION_BLOCKING"[..], mb), (&b"WORLD_SURFACE"[..], ws)] {
        o.push(12);
        o.extend_from_slice(&(k.len() as u16).to_be_bytes());
        o.extend_from_slice(k);
        o.extend_from_slice(&(h.len() as i32).to_be_bytes());
        for v in h {
            o.extend_from_slice(&v.to_be_bytes());
        }
    }
    o.push(0);
    o
}

/// ---- s1165b ---- chn$a MOTION_BLOCKING 판정 `재질.blocksMotion() || !유체.isEmpty()` — 1.16 재질은 1.8 재질을 이어받았으므로
/// 1.8 Material.blocksMovement · isLiquid (block.rs 표) 로 본다. 1.16 에서 재질이 바뀐 1.8 블록은 미확인 (아래 시험 표가 아는 것)
fn motion_blocking(b: u16) -> bool {
    let r = crate::block::row(b >> 4);
    r.blocks_move || r.liquid
}

/// ---- s1165b ---- ahc ChunkBiomeFix (1.15 데이터 고치기 "Leaves fix"): 옛 256 칸 바이옴 → 4×4 한 층, 표본은 칸 **가운데** 열
/// `((z4 << 2) + 2) << 4 | ((x4 << 2) + 2)`, 그 16 개를 64 층에 그대로 복사. 1.8 의 255(아직 안 정함)는 정품 고치기에선 −1 →
/// cfx 가 레지스트리에 없는 번호라 생성기 바이옴으로 채움 — isrv 는 생성기에 묻지 않고 평원(1) (미확인)
pub fn biomes16(bio: &[u8]) -> [i32; 1024] {
    let mut out = [1i32; 1024];
    for i in 0..1024 {
        let (x4, z4) = (i & 3, (i >> 2) & 3);
        let b = bio[(((z4 << 2) + 2) << 4) | ((x4 << 2) + 2)];
        out[i] = if b == 255 { 1 } else { b as i32 };
    }
    out
}

/// ---- s1165b ---- 1.16 에서 블록 엔티티 내용이 블록 상태로 옮겨 간 블록 (해골 144 · 서 있는/벽 현수막 176·177) — 그 자리의 1.8 상태를
/// 기억해 두었다가 타일 패킷(해골 종류·회전, 현수막 바탕색)이 오면 1.16 상태를 고쳐 보낸다 (wire.rs tile_state)
pub fn is_special(st: u16) -> bool {
    matches!(st >> 4, 144 | 176 | 177) || is_door(st) // ---- gui1165 ---- 문: 위칸 상태에 아래칸이 든다 (wire.rs 0x23)
}

pub type Specials = Vec<((i32, i32, i32), u16)>;

/// 1.8.9 청크 데이터 하나 → [빛 0x23, 청크 0x20]
fn convert(x: i32, z: i32, full: bool, mask: u16, sky: bool, data: &[u8], sp: &mut Specials) -> io::Result<Vec<Vec<u8>>> {
    let n = mask.count_ones() as usize;
    let need = n * (8192 + 2048 + if sky { 2048 } else { 0 }) + if full { 256 } else { 0 };
    if data.len() < need {
        return Err(bad("청크 데이터 짧음"));
    }
    let (blk, rest) = data.split_at(n * 8192);
    let (bl, rest) = rest.split_at(n * 2048);
    let (sl, rest) = rest.split_at(if sky { n * 2048 } else { 0 });
    let mut d = Vec::with_capacity(n * 4096);
    let mut blocks = vec![0u16; 4096];
    // WORLD_SURFACE (공기 아님) · MOTION_BLOCKING (막거나 액체): 값 = 맨 위 그런 블록 y + 1
    let mut top = [0u16; 256];
    let mut mtop = [0u16; 256];
    let mut k = 0;
    // ---- gui1165 ---- 바로 아래 섹션 맨 위 층 (섹션 경계에 걸친 문 위칸)
    let mut below: Option<(usize, Vec<u16>)> = None;
    for sy in 0..16 {
        if mask & (1 << sy) == 0 {
            continue;
        }
        let s = &blk[k * 8192..(k + 1) * 8192];
        for (i, b) in blocks.iter_mut().enumerate() {
            *b = u16::from_le_bytes([s[2 * i], s[2 * i + 1]]);
            if is_special(*b) {
                sp.push(((x << 4 | (i & 15) as i32, (sy * 16 + (i >> 8)) as i32, z << 4 | ((i >> 4) & 15) as i32), *b));
            }
            if *b != 0 && state16(*b) != 0 {
                let col = i & 255;
                let h = (sy * 16 + (i >> 8)) as u16 + 1;
                top[col] = top[col].max(h);
                if motion_blocking(*b) {
                    mtop[col] = mtop[col].max(h);
                }
            }
        }
        let mut states: Vec<u32> = blocks.iter().map(|&b| state16(b)).collect();
        for i in 0..4096 {
            if is_door(blocks[i]) && blocks[i] & 8 != 0 {
                let lower = if i >= 256 {
                    blocks[i - 256]
                } else {
                    below.as_ref().filter(|b| b.0 + 1 == sy).map_or(0, |b| b.1[i])
                };
                if let Some(st) = door_upper(blocks[i], lower) {
                    states[i] = st;
                }
            }
        }
        write_states(&mut d, states);
        below = Some((sy, blocks[3840..].to_vec()));
        k += 1;
    }
    // ── 빛 (pw) ──
    let mut lo = Out::id(0x23);
    lo.varint(x).varint(z).bool(true);
    let (mut sky_mask, mut blk_mask, empty_sky, mut empty_blk) = (0i32, 0i32, 0i32, 0i32);
    for sy in 0..16 {
        if mask & (1 << sy) != 0 {
            blk_mask |= 1 << (sy + 1);
        } else if full {
            empty_blk |= 1 << (sy + 1);
        }
    }
    if sky {
        // 하늘: 1.8 에 있는 섹션은 그 값, 없는(빈) 섹션과 위 16 층은 15 (빈 공기 섹션 — 1.8 클라도 하늘빛 15 로 본다)
        for sy in 0..17 {
            if (sy < 16 && mask & (1 << sy) != 0) || full {
                sky_mask |= 1 << (sy + 1);
            }
        }
    }
    lo.varint(sky_mask).varint(blk_mask).varint(empty_sky).varint(empty_blk);
    if sky {
        let mut k = 0;
        for sy in 0..17 {
            if sky_mask & (1 << (sy + 1)) == 0 {
                continue;
            }
            lo.varint(2048);
            if sy < 16 && mask & (1 << sy) != 0 {
                lo.bytes(&sl[k * 2048..(k + 1) * 2048]);
                k += 1;
            } else {
                lo.bytes(&[0xFF; 2048]);
            }
        }
    }
    for k in 0..n {
        lo.varint(2048).bytes(&bl[k * 2048..(k + 1) * 2048]);
    }
    // ── 청크 (pt) ──
    let mut o = Out::id(0x20);
    o.i32(x).i32(z).bool(full).varint(mask as i32);
    let ws = pack(9, 256, top.iter().map(|&v| v as u64));
    let mb = pack(9, 256, mtop.iter().map(|&v| v as u64));
    o.bytes(&heightmap_nbt(&mb, &ws));
    if full {
        o.varint(1024);
        for b in biomes16(&rest[..256]) {
            o.varint(b);
        }
    }
    o.varint(d.len() as i32).bytes(&d).varint(0);
    Ok(vec![lo.0, o.0])
}

fn unload(x: i32, z: i32) -> Vec<u8> {
    let mut o = Out::id(0x1C);
    o.i32(x).i32(z);
    o.0
}

/// S21 본문 (id 뒤). sky = 이 연결 차원에 하늘빛이 있나
pub fn s21(b: &mut Buf, sky: bool, sp: &mut Specials) -> io::Result<Vec<Vec<u8>>> {
    let (x, z, full, mask) = (b.i32()?, b.i32()?, b.bool()?, b.u16()?);
    let len = b.varint()? as usize;
    let data = b.take(len)?;
    if full && mask == 0 {
        return Ok(vec![unload(x, z)]);
    }
    let n = mask.count_ones() as usize;
    let with_sky = n * (8192 + 4096) + if full { 256 } else { 0 };
    let sky = if len == with_sky { true } else if len == with_sky - n * 2048 { false } else { sky };
    convert(x, z, full, mask, sky, data, sp)
}

/// S26 MapChunkBulk 본문 (id 뒤) → 청크마다 빛 + 청크
pub fn s26(b: &mut Buf, sp: &mut Specials) -> io::Result<Vec<Vec<u8>>> {
    let sky = b.bool()?;
    let count = b.varint()? as usize;
    if count > 1024 {
        return Err(bad("청크 묶음 너무 큼"));
    }
    let mut heads = Vec::with_capacity(count);
    for _ in 0..count {
        heads.push((b.i32()?, b.i32()?, b.u16()?));
    }
    let mut out = Vec::new();
    for (x, z, mask) in heads {
        let n = mask.count_ones() as usize;
        let len = n * (8192 + 2048 + if sky { 2048 } else { 0 }) + 256;
        let data = b.take(len)?;
        out.extend(convert(x, z, true, mask, sky, data, sp)?);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 문_위칸은_아래칸_방향_1165() {
        // 아래칸 64:1 (남쪽, 닫힘), 위칸 64:9 (경첩 오른쪽) — 정품 서버 기록(fin1165 pg2.log): 아래 oak_door#31, 위 oak_door#23
        let o = crate::v1165::tables::state_of("minecraft:oak_door").unwrap();
        let lo = state16(64 << 4 | 1);
        assert_eq!(lo - o, 31);
        assert_eq!(door_upper(64 << 4 | 9, 64 << 4 | 1).map(|s| s - o), Some(23));
        assert_eq!(door_upper(64 << 4 | 9, 0), None, "아래칸 없음 = 표 기본값");
        let (_, p) = crate::flat::props_of(door_upper(64 << 4 | 10, 64 << 4 | 5).unwrap()).unwrap();
        assert!(p.contains(&("half", "upper")) && p.contains(&("open", "true")) && p.contains(&("powered", "true")) && p.contains(&("hinge", "left")));
    }

    #[test]
    fn bit_storage_no_span() {
        // 5비트: long 하나에 12개, 길이 = ceil(4096/12) = 342 (1.12 qw 는 320)
        let v = pack(5, 4096, (0..4096).map(|i| (i % 31) as u64));
        assert_eq!(v.len(), 342);
        for i in [0, 11, 12, 13, 4095] {
            assert_eq!(unpack(5, &v, i), (i % 31) as u64);
        }
        assert_eq!(pack(15, 4096, std::iter::empty()).len(), 1024);
        assert_eq!(pack(9, 256, std::iter::empty()).len(), 37);
    }

    #[test]
    fn chunk_one_section() {
        // 섹션 0 만: 바닥 y=0 돌(1:0), 나머지 공기. 하늘빛 있음
        let mut data = Vec::new();
        for i in 0..4096 {
            let v: u16 = if i < 256 { 16 } else { 0 };
            data.extend_from_slice(&v.to_le_bytes());
        }
        data.extend(std::iter::repeat_n(0u8, 2048));
        data.extend(std::iter::repeat_n(0xFFu8, 2048));
        data.extend(std::iter::repeat_n(1u8, 256));
        let mut body = Out::id(0x21);
        body.i32(3).i32(-2).bool(true).u16(1).varint(data.len() as i32).bytes(&data);
        let mut b = Buf::new(&body.0);
        b.varint().unwrap();
        let v = s21(&mut b, true, &mut Vec::new()).unwrap();
        assert_eq!(v.len(), 2);
        // 빛
        let mut l = Buf::new(&v[0]);
        assert_eq!(l.varint().unwrap(), 0x23);
        assert_eq!((l.varint().unwrap(), l.varint().unwrap(), l.bool().unwrap()), (3, -2, true));
        let (sm, bm, es, eb) = (l.varint().unwrap(), l.varint().unwrap(), l.varint().unwrap(), l.varint().unwrap());
        assert_eq!(sm, (1 << 18) - 2, "하늘: 섹션 0..16 (비트 1..17)");
        assert_eq!(bm, 0b10, "블록빛: 섹션 0");
        assert_eq!((es, eb & 0b10), (0, 0));
        assert_eq!(eb, 0x1FFFC, "없는 섹션 1..15 은 빈 블록빛 (비트 2..16)");
        // 청크
        let mut c = Buf::new(&v[1]);
        assert_eq!(c.varint().unwrap(), 0x20);
        assert_eq!((c.i32().unwrap(), c.i32().unwrap(), c.bool().unwrap(), c.varint().unwrap()), (3, -2, true, 1));
        assert_eq!(&c.rest_peek()[..4], &[10, 0, 0, 12], "뿌리 compound 안 long 배열");
        // 높이맵 compound 길이: 3 + (1 + 2 + 15 + 4 + 37*8) + (1 + 2 + 13 + 4 + 37*8) + 1
        let hm = c.take(3 + (1 + 2 + 15 + 4 + 37 * 8) + (1 + 2 + 13 + 4 + 37 * 8) + 1).unwrap();
        assert_eq!(&hm[6..21], b"MOTION_BLOCKING");
        assert_eq!(&hm[3 + 318 + 3..3 + 318 + 16], b"WORLD_SURFACE");
        assert_eq!(c.varint().unwrap(), 1024);
        assert_eq!(c.varint().unwrap(), 1, "바이옴 평원");
        for _ in 1..1024 {
            c.varint().unwrap();
        }
        let len = c.varint().unwrap() as usize;
        let mut s = Buf::new(c.take(len).unwrap());
        assert_eq!(s.i16().unwrap(), 256, "블록 수");
        assert_eq!(s.u8().unwrap(), 4);
        assert_eq!(s.varint().unwrap(), 2, "팔레트 공기+돌");
        assert_eq!((s.varint().unwrap(), s.varint().unwrap()), (0, 1), "1.16 돌 = 1");
        assert_eq!(s.varint().unwrap(), 256, "4비트 → long 256개");
        let first = s.i64().unwrap() as u64;
        assert_eq!(first & 0xF, 1, "첫 칸 돌");
        assert_eq!(c.varint().unwrap(), 0, "타일 0");
    }

    #[test]
    fn heightmaps_and_biome_center() {
        // 섹션 0: y=0 돌, y=1 물(9), y=2 횃불(50), y=3 키 큰 풀(31) — WORLD_SURFACE = 4, MOTION_BLOCKING = 2 (물 위)
        let mut data = Vec::new();
        for i in 0..4096usize {
            let v: u16 = match i >> 8 {
                0 => 16,
                1 => 9 << 4,
                2 => (50 << 4) | 5,
                3 => (31 << 4) | 1,
                _ => 0,
            };
            data.extend_from_slice(&v.to_le_bytes());
        }
        data.extend(std::iter::repeat_n(0u8, 4096));
        // 바이옴: 가운데 열 (2,2) 만 숲(4), 나머지 평원 — 정품 ahc 는 칸 (0,0) 에 4
        let mut bio = vec![1u8; 256];
        bio[(2 << 4) | 2] = 4;
        data.extend(&bio);
        let mut body = Out::id(0x21);
        body.i32(0).i32(0).bool(true).u16(1).varint(data.len() as i32).bytes(&data);
        let mut b = Buf::new(&body.0);
        b.varint().unwrap();
        let v = s21(&mut b, true, &mut Vec::new()).unwrap();
        let mut c = Buf::new(&v[1]);
        c.varint().unwrap();
        c.take(4 + 4 + 1 + 1).unwrap();
        let hm = c.take(3 + 318 + 316 + 1).unwrap().to_vec();
        let longs = |at: usize| -> Vec<u64> { (0..37).map(|k| u64::from_be_bytes(hm[at + 8 * k..at + 8 * k + 8].try_into().unwrap())).collect() };
        let mb = longs(3 + 1 + 2 + 15 + 4);
        let ws = longs(3 + 318 + 1 + 2 + 13 + 4);
        assert_eq!((unpack(9, &mb, 0), unpack(9, &ws, 0)), (2, 4));
        assert_eq!(c.varint().unwrap(), 1024);
        let bios: Vec<i32> = (0..1024).map(|_| c.varint().unwrap()).collect();
        assert_eq!((bios[0], bios[1], bios[16], bios[1023 - 15]), (4, 1, 4, 4), "가운데 표본, 64층 복사");
    }

    #[test]
    fn empty_mask_unloads() {
        let mut body = Out::id(0x21);
        body.i32(1).i32(2).bool(true).u16(0).varint(0);
        let mut b = Buf::new(&body.0);
        b.varint().unwrap();
        assert_eq!(s21(&mut b, true, &mut Vec::new()).unwrap(), vec![unload(1, 2)]);
    }
}
