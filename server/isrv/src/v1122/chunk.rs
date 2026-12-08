//! 청크 패킷: 1.8.9 S21(go)·S26(MapChunkBulk) 본문 → 1.12.2 ChunkData(je, 0x20) / UnloadChunk(jb, 0x1D).
//! 정품 1.12.2: je.a(gy, axw, boolean, int) — 섹션마다 axp.b(gy)(비트 수 byte · 팔레트 · long 배열) + 블록빛 + (하늘빛),
//! 끝에 바이옴 256(groundUp), 그 뒤 타일 NBT 개수 + NBT. 팔레트 고르기 axp.b(int): ≤4 → 4 선형(axy), ≤8 해시(axv),
//! 그 밖 전역(axu — 비트 rk.d(aow.i.a()) = 13, axu.b(gy) 는 varint 0). 처음에 공기를 팔레트 0 에 넣는다.
//! 1.8.9 S21 본문은 [블록 u16 LE ×4096]×n → [블록빛 2048]×n → [하늘빛 2048]×n(하늘 있을 때) → 바이옴 256(groundUp).

use crate::proto::{put_varint, Buf, Out};
use std::io;

/// 전역 팔레트 비트 수 (rk.d(aow.i.a()) — 1.12.2 의 등록 상태 수 → 13, 클라 레인 대조)
pub const GLOBAL_BITS: u32 = 13;

fn bad(m: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, m.to_string())
}

/// 섹션 하나의 블록 (1.8.9 `id<<4|meta`, 색인 y<<8|z<<4|x — 1.12 axp.b(x,y,z) 와 같은 순서) → axp.b(gy) 바이트
pub fn write_section_blocks(out: &mut Vec<u8>, blocks: &[u16]) {
    // 팔레트: 공기 먼저(axp.b(int) 가 a(공기)), 그다음 나오는 순서
    let mut pal: Vec<u16> = vec![0];
    let mut idx: Vec<u16> = Vec::with_capacity(4096);
    let mut seen: std::collections::HashMap<u16, u16> = std::collections::HashMap::new();
    seen.insert(0, 0);
    for &s in blocks {
        let i = *seen.entry(s).or_insert_with(|| {
            pal.push(s);
            (pal.len() - 1) as u16
        });
        idx.push(i);
    }
    // 정품은 하나씩 넣으며 b(비트+1) 로 늘린다 → 지금 개수를 담는 가장 작은 비트 (최소 4)
    let need = (usize::BITS - (pal.len() - 1).leading_zeros()).max(1);
    let (bits, global) = if need <= 4 {
        (4, false)
    } else if need <= 8 {
        (need, false)
    } else {
        (GLOBAL_BITS, true)
    };
    out.push(bits as u8);
    if global {
        put_varint(out, 0);
    } else {
        put_varint(out, pal.len() as i32);
        for &s in &pal {
            put_varint(out, s as i32);
        }
    }
    let longs = pack(bits, (0..4096).map(|i| if global { blocks[i] as u64 } else { idx[i] as u64 }));
    put_varint(out, longs.len() as i32);
    for l in longs {
        out.extend_from_slice(&l.to_be_bytes());
    }
}

/// qw BitArray: 항목 i 는 비트 i*bits 부터, long 경계를 넘을 수 있다 (낮은 비트부터)
pub fn pack(bits: u32, vals: impl Iterator<Item = u64>) -> Vec<u64> {
    let n = (4096 * bits as usize).div_ceil(64);
    let mut v = vec![0u64; n];
    let mask = (1u64 << bits) - 1;
    for (i, x) in vals.enumerate() {
        let x = x & mask;
        let bit = i * bits as usize;
        let (w, o) = (bit / 64, bit % 64);
        v[w] |= x << o;
        if o + bits as usize > 64 {
            v[w + 1] |= x >> (64 - o);
        }
    }
    v
}

/// qw.a(int) — 시험용 되읽기
pub fn unpack(bits: u32, v: &[u64], i: usize) -> u64 {
    let mask = (1u64 << bits) - 1;
    let bit = i * bits as usize;
    let (w, o) = (bit / 64, bit % 64);
    let mut x = v[w] >> o;
    if o + bits as usize > 64 {
        x |= v[w + 1] << (64 - o);
    }
    x & mask
}

/// 1.8.9 청크 데이터 하나 → 1.12 0x20 본문 (UnloadChunk 는 따로)
fn convert(x: i32, z: i32, full: bool, mask: u16, sky: bool, data: &[u8]) -> io::Result<Vec<u8>> {
    let n = mask.count_ones() as usize;
    let need = n * (8192 + 2048 + if sky { 2048 } else { 0 }) + if full { 256 } else { 0 };
    if data.len() < need {
        return Err(bad("청크 데이터 짧음"));
    }
    let (blk, rest) = data.split_at(n * 8192);
    let (bl, rest) = rest.split_at(n * 2048);
    let (sl, rest) = rest.split_at(if sky { n * 2048 } else { 0 });
    let mut d = Vec::with_capacity(n * 6000 + 256);
    let mut blocks = vec![0u16; 4096];
    for k in 0..n {
        let s = &blk[k * 8192..(k + 1) * 8192];
        for (i, b) in blocks.iter_mut().enumerate() {
            *b = u16::from_le_bytes([s[2 * i], s[2 * i + 1]]);
        }
        write_section_blocks(&mut d, &blocks);
        d.extend_from_slice(&bl[k * 2048..(k + 1) * 2048]);
        if sky {
            d.extend_from_slice(&sl[k * 2048..(k + 1) * 2048]);
        }
    }
    if full {
        d.extend_from_slice(&rest[..256]);
    }
    let mut o = Out::id(0x20);
    o.i32(x).i32(z).bool(full).varint(mask as i32).varint(d.len() as i32).bytes(&d).varint(0);
    Ok(o.0)
}

fn unload(x: i32, z: i32) -> Vec<u8> {
    let mut o = Out::id(0x1D);
    o.i32(x).i32(z);
    o.0
}

/// S21 본문 (id 뒤). sky = 이 연결의 차원에 하늘빛이 있나 (오버월드). 길이로도 맞는지 본다
pub fn s21(b: &mut Buf, sky: bool) -> io::Result<Vec<Vec<u8>>> {
    let (x, z, full, mask) = (b.i32()?, b.i32()?, b.bool()?, b.u16()?);
    let len = b.varint()? as usize;
    let data = b.take(len)?;
    if full && mask == 0 {
        return Ok(vec![unload(x, z)]);
    }
    let n = mask.count_ones() as usize;
    // 길이로 하늘빛 유무를 다시 정한다 (dim 이 바뀐 직후 순서 꼬임 대비)
    let with_sky = n * (8192 + 4096) + if full { 256 } else { 0 };
    let sky = if len == with_sky { true } else if len == with_sky - n * 2048 { false } else { sky };
    Ok(vec![convert(x, z, full, mask, sky, data)?])
}

/// S26 MapChunkBulk 본문 (id 뒤) → 청크마다 0x20
pub fn s26(b: &mut Buf) -> io::Result<Vec<Vec<u8>>> {
    let sky = b.bool()?;
    let count = b.varint()? as usize;
    let mut metas = Vec::with_capacity(count);
    for _ in 0..count {
        metas.push((b.i32()?, b.i32()?, b.u16()?));
    }
    let mut out = Vec::with_capacity(count);
    for (x, z, mask) in metas {
        let n = mask.count_ones() as usize;
        let len = n * (8192 + 2048 + if sky { 2048 } else { 0 }) + 256;
        let data = b.take(len)?;
        out.push(if mask == 0 { convert(x, z, true, 0, sky, data)? } else { convert(x, z, true, mask, sky, data)? });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bitarray_roundtrip() {
        for bits in [4u32, 5, 7, 8, 13] {
            let vals: Vec<u64> = (0..4096u64).map(|i| (i * 2654435761) % (1 << bits)).collect();
            let p = pack(bits, vals.iter().copied());
            assert_eq!(p.len(), (4096 * bits as usize).div_ceil(64));
            for (i, &v) in vals.iter().enumerate() {
                assert_eq!(unpack(bits, &p, i), v, "bits {bits} i {i}");
            }
        }
    }

    fn read_section(b: &mut Buf) -> Vec<u16> {
        let bits = b.u8().unwrap() as u32;
        let pal: Vec<i32> = if bits <= 8 {
            let n = b.varint().unwrap();
            (0..n).map(|_| b.varint().unwrap()).collect()
        } else {
            assert_eq!(b.varint().unwrap(), 0);
            vec![]
        };
        let n = b.varint().unwrap() as usize;
        let longs: Vec<u64> = (0..n).map(|_| b.i64().unwrap() as u64).collect();
        (0..4096)
            .map(|i| {
                let v = unpack(bits, &longs, i);
                if bits <= 8 { pal[v as usize] as u16 } else { v as u16 }
            })
            .collect()
    }

    #[test]
    fn section_palettes() {
        // 돌만 (선형 4비트, 팔레트 [공기, 돌])
        let one = vec![1u16 << 4; 4096];
        let mut d = Vec::new();
        write_section_blocks(&mut d, &one);
        assert_eq!(d[0], 4);
        assert_eq!(&d[1..4], &[2, 0, 16]);
        assert_eq!(read_section(&mut Buf::new(&d)), one);
        // 상태 20 개 → 5비트 해시, 300 개 → 전역 13비트
        for (kinds, bits) in [(20u16, 5u8), (200, 8), (300, 13)] {
            let v: Vec<u16> = (0..4096u16).map(|i| (i % kinds) << 4).collect();
            let mut d = Vec::new();
            write_section_blocks(&mut d, &v);
            assert_eq!(d[0], bits, "{kinds}");
            assert_eq!(read_section(&mut Buf::new(&d)), v);
        }
    }

    #[test]
    fn s21_to_je() {
        // 섹션 0 하나, 하늘빛 있음, groundUp
        let mut data = Vec::new();
        for i in 0..4096u16 {
            data.extend_from_slice(&((if i < 256 { 7u16 } else { 0 }) << 4).to_le_bytes());
        }
        data.extend(vec![0x11u8; 2048]);
        data.extend(vec![0xFFu8; 2048]);
        data.extend(vec![1u8; 256]);
        let mut o = Out::id(0x21);
        o.i32(3).i32(-2).bool(true).u16(1).varint(data.len() as i32).bytes(&data);
        let mut b = Buf::new(&o.0);
        b.varint().unwrap();
        let r = s21(&mut b, true).unwrap();
        let mut b = Buf::new(&r[0]);
        assert_eq!(b.varint().unwrap(), 0x20);
        assert_eq!((b.i32().unwrap(), b.i32().unwrap(), b.bool().unwrap(), b.varint().unwrap()), (3, -2, true, 1));
        let _len = b.varint().unwrap();
        let blocks = read_section(&mut b);
        assert_eq!(blocks[0], 7 << 4);
        assert_eq!(blocks[256], 0);
        assert_eq!(b.take(2048).unwrap()[0], 0x11);
        assert_eq!(b.take(2048).unwrap()[0], 0xFF);
        assert_eq!(b.take(256).unwrap()[0], 1);
        assert_eq!(b.varint().unwrap(), 0, "타일 NBT 0 개");
        assert_eq!(b.left(), 0);
        // 빈 마스크 groundUp → UnloadChunk
        let mut o = Out::id(0x21);
        o.i32(3).i32(-2).bool(true).u16(0).varint(0);
        let mut b = Buf::new(&o.0);
        b.varint().unwrap();
        let r = s21(&mut b, true).unwrap();
        assert_eq!(r[0][0], 0x1D);
    }
}
