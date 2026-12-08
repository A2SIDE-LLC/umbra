//! 1.7.10 와이어 번역 단위 시험. 기대 바이트는 1.7.10 패킷 클래스의 b(et)/a(et) 순서대로 손으로 쓴 것.
use super::*;
use crate::proto::Out;
use std::io::Read;

fn d(down: &mut Down, o: Out) -> Vec<Vec<u8>> {
    down.down(&o.0)
}
fn play() -> Down {
    let mut x = Down::new();
    x.play = true;
    x
}

#[test]
fn login_phase_passthrough_until_success() {
    let mut x = Down::new();
    let mut o = Out::id(0x02);
    o.string("00000000-0000-0000-0000-000000000000").string("a");
    // 로그인 성공은 그대로 (1.7 js 같은 형식), 그다음부터 놀이 번역
    assert_eq!(x.down(&o.0), vec![o.0.clone()]);
    assert!(x.play);
    let mut k = Out::id(0x00);
    k.varint(300);
    assert_eq!(x.down(&k.0), vec![vec![0x00, 0, 0, 1, 44]]);
}

#[test]
fn join_chat_poslook_health() {
    let mut x = play();
    let mut o = Out::id(0x01);
    o.i32(7).u8(1).i8(0).u8(2).u8(20).string("customized").bool(false);
    let r = d(&mut x, o);
    let mut e = vec![0x01, 0, 0, 0, 7, 1, 0, 2, 20];
    put_string(&mut e, "default");
    assert_eq!(r, vec![e]);
    // 채팅: 위치 byte 빠짐, 액션바(2)는 버림
    let mut c = Out::id(0x02);
    c.string("{\"text\":\"hi\"}").u8(0);
    let mut e = vec![0x02];
    put_string(&mut e, "{\"text\":\"hi\"}");
    assert_eq!(d(&mut x, c), vec![e]);
    let mut c = Out::id(0x02);
    c.string("{\"text\":\"bar\"}").u8(2);
    assert!(d(&mut x, c).is_empty());
    // S08: y + 1.62F (1.7 nh.a(double…)), 끝 onGround false
    let mut p = Out::id(0x08);
    p.f64(1.5).f64(4.0).f64(-2.5).f32(90.0).f32(10.0).u8(0);
    let r = d(&mut x, p).remove(0);
    let mut b = Buf::new(&r);
    assert_eq!(b.varint().unwrap(), 8);
    assert_eq!(b.f64().unwrap(), 1.5);
    assert_eq!(b.f64().unwrap(), 4.0 + 1.62f32 as f64);
    assert_eq!(b.f64().unwrap(), -2.5);
    assert_eq!((b.f32().unwrap(), b.f32().unwrap()), (90.0, 10.0));
    assert_eq!(b.u8().unwrap(), 0);
    assert_eq!(b.left(), 0);
    // S06: 배고픔 short
    let mut h = Out::id(0x06);
    h.f32(20.0).varint(17).f32(5.0);
    assert_eq!(d(&mut x, h), vec![vec![0x06, 0x41, 0xa0, 0, 0, 0, 17, 0x40, 0xa0, 0, 0]]);
    // 1.8 전용 (타이틀·월드보더·난이도) 버림, 리소스팩은 MC|RPack
    for id in [0x41, 0x44, 0x45, 0x47] {
        let mut o = Out::id(id);
        o.varint(0);
        assert!(d(&mut x, o).is_empty(), "{id:#x}");
    }
    let mut rp = Out::id(0x48);
    rp.string("http://a/b.zip").string("h");
    let mut e = vec![0x3F];
    put_string(&mut e, "MC|RPack");
    e.extend_from_slice(&[0, 14]);
    e.extend_from_slice(b"http://a/b.zip");
    assert_eq!(d(&mut x, rp), vec![e]);
}

#[test]
fn block_change_and_multi_downgrade_18_only() {
    let mut x = play();
    let mut o = Out::id(0x23);
    o.pos(10, 64, -3).varint(1 << 4 | 1); // 화강암 → 돌
    assert_eq!(d(&mut x, o), vec![vec![0x23, 0, 0, 0, 10, 64, 0xff, 0xff, 0xff, 0xfd, 1, 0]]);
    let mut o = Out::id(0x23);
    o.pos(0, 5, 0).varint(53 << 4 | 3); // 참나무 계단 meta 3 그대로
    assert_eq!(d(&mut x, o), vec![vec![0x23, 0, 0, 0, 0, 5, 0, 0, 0, 0, 53, 3]]);
    let mut m = Out::id(0x22);
    m.i32(1).i32(2).varint(2).u16(0x1234).varint(165 << 4).u16(0x0001).varint(2 << 4);
    let r = d(&mut x, m).remove(0);
    let mut e = vec![0x22, 0, 0, 0, 1, 0, 0, 0, 2, 0, 2, 0, 0, 0, 8];
    e.extend_from_slice(&[0x12, 0x34]);
    e.extend_from_slice(&((35u16 << 4) | 5).to_be_bytes());
    e.extend_from_slice(&[0, 1]);
    e.extend_from_slice(&(2u16 << 4).to_be_bytes());
    assert_eq!(r, e);
}

/// 1.8 열: 섹션 y=4 하나 + 바이옴, 하늘빛 있음
fn col18() -> (Vec<u8>, u16) {
    let mut v = Vec::new();
    for i in 0..4096u16 {
        let st: u16 = match i {
            0 => 1 << 4,       // 돌
            1 => 1 << 4 | 3,   // 섬록암 → 돌
            2 => 300 << 4 | 7, // 모드 블록 id 300 (Add 배열)
            3 => 35 << 4 | 14, // 빨간 양털
            _ => 0,
        };
        v.extend_from_slice(&st.to_le_bytes());
    }
    v.extend(std::iter::repeat_n(0x21u8, 2048)); // 블록빛
    v.extend(std::iter::repeat_n(0xf0u8, 2048)); // 하늘빛
    v.extend((0..256).map(|i| i as u8)); // 바이옴
    (v, 1 << 4)
}

fn inflate(z: &[u8]) -> Vec<u8> {
    let mut o = Vec::new();
    flate2::read::ZlibDecoder::new(z).read_to_end(&mut o).unwrap();
    o
}

#[test]
fn chunk_s21_to_gx() {
    let (col, mask) = col18();
    let mut o = Out::id(0x21);
    o.i32(3).i32(-1).bool(true).u16(mask).varint(col.len() as i32).bytes(&col);
    let r = play().down(&o.0).remove(0);
    let mut b = Buf::new(&r);
    assert_eq!(b.varint().unwrap(), 0x21);
    assert_eq!((b.i32().unwrap(), b.i32().unwrap(), b.bool().unwrap()), (3, -1, true));
    assert_eq!(b.u16().unwrap(), 1 << 4);
    assert_eq!(b.u16().unwrap(), 1 << 4, "Add 마스크 (id 300)");
    let n = b.i32().unwrap() as usize;
    let raw = inflate(b.take(n).unwrap());
    assert_eq!(b.left(), 0);
    // gx.a: Blocks 4096, Meta 2048, 블록빛 2048, 하늘빛 2048, Add 2048, 바이옴 256
    assert_eq!(raw.len(), 4096 + 2048 * 4 + 256);
    assert_eq!(&raw[..4], &[1, 1, 300u16 as u8, 35]);
    assert_eq!(raw[4096], 0x00, "돌 meta 0 · 섬록암 → 돌 0");
    assert_eq!(raw[4097], 0xe7, "meta 7 (i=2), 14 (i=3)");
    assert!(raw[6144..8192].iter().all(|&v| v == 0x21));
    assert!(raw[8192..10240].iter().all(|&v| v == 0xf0));
    assert_eq!(raw[10240 + 1], 0x01, "Add: i=2 → 상위 니블 1 (아래 니블 자리, i 짝수)");
    assert_eq!(raw[10240], 0x00);
    assert_eq!(raw[12288 + 255], 255);
}

#[test]
fn chunk_unload_and_bulk() {
    // 내리기: 통째·마스크 0·빈 데이터
    let mut o = Out::id(0x21);
    o.i32(0).i32(0).bool(true).u16(0).varint(0);
    let r = play().down(&o.0).remove(0);
    let mut b = Buf::new(&r);
    b.varint().unwrap();
    b.take(9).unwrap();
    assert_eq!((b.u16().unwrap(), b.u16().unwrap()), (0, 0));
    let n = b.i32().unwrap() as usize;
    assert_eq!(inflate(b.take(n).unwrap()).len(), 256, "바이옴만");
    // 묶음: 열 둘 → gz (short 수, int 길이, bool 하늘빛, zlib, 열 메타 뒤)
    let (col, mask) = col18();
    let mut o = Out::id(0x26);
    o.bool(true).varint(2).i32(0).i32(0).u16(mask).i32(1).i32(0).u16(mask).bytes(&col).bytes(&col);
    let r = play().down(&o.0).remove(0);
    let mut b = Buf::new(&r);
    assert_eq!(b.varint().unwrap(), 0x26);
    assert_eq!(b.i16().unwrap(), 2);
    let n = b.i32().unwrap() as usize;
    assert!(b.bool().unwrap());
    let raw = inflate(b.take(n).unwrap());
    assert_eq!(raw.len(), 2 * (4096 + 2048 * 4 + 256));
    for cx in 0..2 {
        assert_eq!((b.i32().unwrap(), b.i32().unwrap(), b.u16().unwrap(), b.u16().unwrap()), (cx, 0, mask, mask));
    }
    assert_eq!(b.left(), 0);
}

#[test]
fn tab_list_and_spawn_player_use_names() {
    let mut x = play();
    let u: u128 = 0x1234_5678_9abc_def0_1234_5678_9abc_def0;
    let mut o = Out::id(0x38);
    o.varint(0).varint(1).uuid(u).string("Steve").varint(1).string("textures").string("v").bool(true).string("sig").varint(0).varint(30).bool(false);
    let mut e = vec![0x38];
    put_string(&mut e, "Steve");
    e.extend_from_slice(&[1, 0, 30]);
    assert_eq!(d(&mut x, o), vec![e]);
    // 핑
    let mut o = Out::id(0x38);
    o.varint(2).varint(1).uuid(u).varint(77);
    let mut e = vec![0x38];
    put_string(&mut e, "Steve");
    e.extend_from_slice(&[1, 0, 77]);
    assert_eq!(d(&mut x, o), vec![e]);
    // S0C: UUID 문자열·이름·속성(서명)
    let mut s = Out::id(0x0C);
    s.varint(5).uuid(u).i32(32).i32(64).i32(-32).i8(0).i8(0).i16(0).u8(0).i8(0).u8(0x7F);
    let r = d(&mut x, s).remove(0);
    let mut b = Buf::new(&r);
    assert_eq!(b.varint().unwrap(), 0x0C);
    assert_eq!(b.varint().unwrap(), 5);
    assert_eq!(b.string(36).unwrap(), "12345678-9abc-def0-1234-56789abcdef0");
    assert_eq!(b.string(16).unwrap(), "Steve");
    assert_eq!(b.varint().unwrap(), 1);
    assert_eq!((b.string(99).unwrap(), b.string(99).unwrap(), b.string(99).unwrap()), ("textures".into(), "v".into(), "sig".into()));
    assert_eq!(b.take(16).unwrap(), &[0, 0, 0, 32, 0, 0, 0, 64, 0xff, 0xff, 0xff, 0xe0, 0, 0, 0, 0]);
    assert_eq!(b.rest(), &[0, 0, 0x7f]);
    // 제거 → (이름, false, 9999)
    let mut o = Out::id(0x38);
    o.varint(4).varint(1).uuid(u);
    let mut e = vec![0x38];
    put_string(&mut e, "Steve");
    e.extend_from_slice(&[0, 0x27, 0x0f]);
    assert_eq!(d(&mut x, o), vec![e]);
}

#[test]
fn entity_meta_numbers() {
    let mut x = play();
    // 돼지(90): 이름표 2·3 → 10·11, 4(조용함)·15(NoAI) 버림, 12 나이 byte → int
    let mut o = Out::id(0x0F);
    o.varint(9).u8(90).i32(0).i32(0).i32(0).i8(0).i8(0).i8(0).i16(0).i16(0).i16(0);
    o.u8(0).i8(0).u8(4 << 5 | 2).string("P").u8(3).i8(1).u8(4).i8(1).u8(15).i8(1).u8(12).i8(-1).u8(0x7f);
    let r = d(&mut x, o).remove(0);
    let meta = &r[r.len() - 18..];
    let mut e = vec![0, 0, 4 << 5 | 10];
    put_string(&mut e, "P");
    e.extend_from_slice(&[11, 1, 2 << 5 | 12, 0xff, 0xff, 0xff, 0xff, 0x7f]);
    assert_eq!(&r[r.len() - e.len()..], &e[..], "{meta:?}");
    // 엔더맨(58) 16 short 상태(풀 31:1 → id | meta<<12) → 16 byte id, 17 byte meta
    let mut o = Out::id(0x0F);
    o.varint(10).u8(58).i32(0).i32(0).i32(0).i8(0).i8(0).i8(0).i16(0).i16(0).i16(0);
    o.u8(1 << 5 | 16).i16(31 | 1 << 12).u8(0x7f);
    let r = d(&mut x, o).remove(0);
    assert_eq!(&r[r.len() - 5..], &[16, 31, 17, 1, 0x7f]);
    // 액자(물체 71): 8·9 → 2·3
    let mut o = Out::id(0x0E);
    o.varint(11).u8(71).i32(0).i32(0).i32(0).i8(0).i8(0).i32(0);
    d(&mut x, o);
    let mut m = Out::id(0x1C);
    m.varint(11).u8(5 << 5 | 8).i16(-1).u8(9).i8(2).u8(0x7f);
    assert_eq!(d(&mut x, m), vec![vec![0x1C, 0, 0, 0, 11, 5 << 5 | 2, 0xff, 0xff, 3, 2, 0x7f]]);
    // 사람 스킨 부분 10 → 16 망토 숨김 비트
    let mut m = Out::id(0x1C);
    m.varint(1).u8(10).i8(0x7e).u8(0x7f);
    x.kinds.insert(1, Kind::Player);
    assert_eq!(d(&mut x, m), vec![vec![0x1C, 0, 0, 0, 1, 16, 2, 0x7f]]);
}

#[test]
fn missing_entities_hidden() {
    let mut x = play();
    // 토끼(101) 생성 → 버림, 뒤따르는 속도·움직임도 버림, 지우기 목록에서도 뺌
    let mut o = Out::id(0x0F);
    o.varint(20).u8(101).i32(0).i32(0).i32(0).i8(0).i8(0).i8(0).i16(0).i16(0).i16(0).u8(0x7f);
    assert!(d(&mut x, o).is_empty());
    let mut v = Out::id(0x12);
    v.varint(20).i16(1).i16(1).i16(1);
    assert!(d(&mut x, v).is_empty());
    let mut del = Out::id(0x13);
    del.varint(2).varint(20).varint(21);
    assert_eq!(d(&mut x, del), vec![vec![0x13, 1, 0, 0, 0, 21]]);
    // 갑옷 거치대(물체 78)
    let mut o = Out::id(0x0E);
    o.varint(30).u8(78).i32(0).i32(0).i32(0).i8(0).i8(0).i32(0);
    assert!(d(&mut x, o).is_empty());
    // 떨어지는 블록 data: 상태 id(id | meta<<12) → id | meta<<16, data > 0 이면 속도
    let mut o = Out::id(0x0E);
    o.varint(31).u8(70).i32(0).i32(0).i32(0).i8(0).i8(0).i32(12 | 1 << 12).i16(0).i16(-5).i16(0);
    let r = d(&mut x, o).remove(0);
    assert_eq!(&r[r.len() - 10..], &[0, 1, 0, 12, 0, 0, 0xff, 0xfb, 0, 0]);
}

#[test]
fn window_title_and_furnace_props() {
    let mut x = play();
    let mut o = Out::id(0x2D);
    o.u8(3).string("minecraft:furnace").string("{\"translate\":\"container.furnace\"}").u8(3);
    let mut e = vec![0x2D, 3, 2];
    put_string(&mut e, "container.furnace");
    e.extend_from_slice(&[3, 0]);
    assert_eq!(d(&mut x, o), vec![e]);
    // 1.8 화로 2 요리 → 1.7 0 / 3 요리 전체 → 없음
    let mut p = Out::id(0x31);
    p.u8(3).i16(2).i16(100);
    assert_eq!(d(&mut x, p), vec![vec![0x31, 3, 0, 0, 0, 100]]);
    let mut p = Out::id(0x31);
    p.u8(3).i16(3).i16(200);
    assert!(d(&mut x, p).is_empty());
    let mut o = Out::id(0x2D);
    o.u8(4).string("minecraft:chest").string("{\"text\":\"내 상자\"}").u8(27);
    let mut e = vec![0x2D, 4, 0];
    put_string(&mut e, "내 상자");
    e.extend_from_slice(&[27, 1]);
    assert_eq!(d(&mut x, o), vec![e]);
}

#[test]
fn slot_nbt_gzip() {
    let mut t = crate::nbt::Compound::new();
    t.set("x", crate::nbt::Tag::Int(5));
    let it = crate::proto::Item { id: 276, count: 1, damage: 2, tag: Some(t) };
    let mut o = Out::id(0x2F);
    o.i8(0).i16(36).slot(Some(&it));
    let r = play().down(&o.0).remove(0);
    let mut b = Buf::new(&r);
    b.varint().unwrap();
    b.take(3).unwrap();
    assert_eq!((b.i16().unwrap(), b.u8().unwrap(), b.i16().unwrap()), (276, 1, 2));
    let n = b.i16().unwrap() as usize;
    let mut raw = Vec::new();
    flate2::read::GzDecoder::new(b.take(n).unwrap()).read_to_end(&mut raw).unwrap();
    assert_eq!(raw, crate::nbt::write(it.tag.as_ref().unwrap()));
    // 거꾸로 (C→S 슬롯)
    let mut back = Vec::new();
    slot17_to18(&mut Buf::new(&r[4..]), &mut back).unwrap();
    assert_eq!(Buf::new(&back).slot().unwrap(), Some(it));
}

#[test]
fn up_client_packets() {
    // C04: x, minY, stance, z, og → x, y, z, og
    let mut o = Out::id(0x04);
    o.f64(1.0).f64(4.0).f64(5.62).f64(2.0).bool(true);
    let mut e = Out::id(0x04);
    e.f64(1.0).f64(4.0).f64(2.0).bool(true).f64(5.62 - 4.0);
    assert_eq!(up(&o.0).unwrap(), Some(e.0), "1.8 본문 + 꼬리 stance − minY");
    // −999/−999 (nh: j()=false) 는 꼬리 NaN
    let mut o = Out::id(0x06);
    o.f64(1.0).f64(-999.0).f64(-999.0).f64(2.0).f32(0.0).f32(0.0).bool(true);
    let u = up(&o.0).unwrap().unwrap();
    assert!(f64::from_be_bytes(u[u.len() - 8..].try_into().unwrap()).is_nan());
    // C0A: 동작 1 만
    let mut o = Out::id(0x0A);
    o.i32(5).i8(1);
    assert_eq!(up(&o.0).unwrap(), Some(vec![0x0A]));
    let mut o = Out::id(0x0A);
    o.i32(5).i8(2);
    assert_eq!(up(&o.0).unwrap(), None);
    // C0B 행동 1부터 → 0부터
    let mut o = Out::id(0x0B);
    o.i32(5).i8(4).i32(0);
    assert_eq!(up(&o.0).unwrap(), Some(vec![0x0B, 5, 3, 0]));
    // C08 블록 없이 쓰기 (-1, 255, -1, 면 255)
    let mut o = Out::id(0x08);
    o.i32(-1).u8(255).i32(-1).u8(255).i16(-1).u8(0).u8(0).u8(0);
    let r = up(&o.0).unwrap().unwrap();
    let mut b = Buf::new(&r);
    b.varint().unwrap();
    assert_eq!(b.pos().unwrap(), (-1, -1, -1));
    assert_eq!(b.u8().unwrap(), 255);
    // C07: int x, ubyte y, int z
    let mut o = Out::id(0x07);
    o.u8(0).i32(10).u8(64).i32(-3).u8(1);
    let r = up(&o.0).unwrap().unwrap();
    let mut b = Buf::new(&r);
    b.varint().unwrap();
    assert_eq!((b.u8().unwrap(), b.pos().unwrap(), b.u8().unwrap()), (0, (10, 64, -3), 1));
    // C00 int → varint, C16 byte → varint, C14 글자 + 겨눔 없음
    assert_eq!(up(&[0, 0, 0, 1, 44]).unwrap(), Some(vec![0, 0xac, 2]));
    assert_eq!(up(&[0x16, 0]).unwrap(), Some(vec![0x16, 0]));
    let mut o = Out::id(0x14);
    o.string("/ti");
    let mut e = o.0.clone();
    e.push(0);
    assert_eq!(up(&o.0).unwrap(), Some(e));
    // C12 표지판: 맨 글자 → JSON 문자열
    let mut o = Out::id(0x12);
    o.i32(1).i16(70).i32(2).string("a").string("").string("\"q").string("d");
    let r = up(&o.0).unwrap().unwrap();
    let mut b = Buf::new(&r);
    b.varint().unwrap();
    assert_eq!(b.pos().unwrap(), (1, 70, 2));
    assert_eq!(b.string(384).unwrap(), "\"a\"");
    assert_eq!(b.string(384).unwrap(), "\"\"");
    assert_eq!(b.string(384).unwrap(), "\"\\\"q\"");
    // C15: 망토 bool → 스킨 부분
    let mut o = Out::id(0x15);
    o.string("en_US").u8(8).u8(0).bool(true).u8(2).bool(false);
    let mut e = Out::id(0x15);
    e.string("en_US").u8(8).u8(0).bool(true).u8(0x7e);
    assert_eq!(up(&o.0).unwrap(), Some(e.0));
    // C17 MC|Brand 맨 바이트 → 문자열
    let mut o = Out::id(0x17);
    o.string("MC|Brand").i16(7).bytes(b"vanilla");
    let mut e = Out::id(0x17);
    e.string("MC|Brand").string("vanilla");
    assert_eq!(up(&o.0).unwrap(), Some(e.0));
    // C02: int, byte → varint, varint
    let mut o = Out::id(0x02);
    o.i32(300).i8(1);
    assert_eq!(up(&o.0).unwrap(), Some(vec![0x02, 0xac, 2, 1]));
}

#[test]
fn login_arrays_short() {
    let p = login_enc_req("", &[1, 2, 3], &[9, 9, 9, 9]);
    assert_eq!(p, vec![0x01, 0, 0, 3, 1, 2, 3, 0, 4, 9, 9, 9, 9]);
    let (s, t) = login_enc_resp(&mut Buf::new(&[0, 2, 7, 7, 0, 1, 5])).unwrap();
    assert_eq!((s, t), (vec![7, 7], vec![5]));
}

#[test]
fn particles_and_map() {
    let mut x = play();
    let mut o = Out::id(0x2A);
    o.i32(37).bool(false).f32(0.0).f32(0.0).f32(0.0).f32(0.0).f32(0.0).f32(0.0).f32(0.0).i32(5).varint(1 | 2 << 12);
    let r = d(&mut x, o).remove(0);
    let mut b = Buf::new(&r);
    b.varint().unwrap();
    assert_eq!(b.string(64).unwrap(), "blockcrack_1_0", "화강암 → 돌");
    b.take(28).unwrap();
    assert_eq!(b.i32().unwrap(), 5);
    assert_eq!(b.left(), 0);
    // 장벽 입자(35)는 1.7 에 없음
    let mut o = Out::id(0x2A);
    o.i32(35).bool(false).bytes(&[0; 28]).i32(1);
    assert!(d(&mut x, o).is_empty());
    // 지도: 배율·아이콘·열(2) → 패킷 4개
    let mut m = Out::id(0x34);
    m.varint(3).u8(1).varint(0).u8(2).u8(2).u8(5).u8(6).varint(4).bytes(&[1, 2, 3, 4]);
    let r = d(&mut x, m);
    assert_eq!(r.len(), 4);
    assert_eq!(r[0], vec![0x34, 3, 0, 2, 2, 1]);
    assert_eq!(r[2], vec![0x34, 3, 0, 5, 0, 5, 6, 1, 3]);
    assert_eq!(r[3], vec![0x34, 3, 0, 5, 0, 6, 6, 2, 4]);
}
