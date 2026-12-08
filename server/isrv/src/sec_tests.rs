//! **isrvsec** 공개 서버용 방어 시험 (악의적인 클라를 가정). 각 시험 이름 = 막은 구멍. 정품 대조는 sec 문서
//! (docs/lanes/isrvsec.md) 표에 있다. 모두 소켓 없는 시험 연결(Conn::test)로 Server::handle 을 직접 부른다.

use crate::conn::{Conn, Msg};
use crate::nbt::Tag;
use crate::player::Player;
use crate::proto::{Item, Out};
use crate::server::{test_server, Server};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

fn with_players(tag: &str, names: &[&str]) -> (Server, Vec<Receiver<Msg>>) {
    let mut srv = test_server(tag, 2);
    let mut rxs = Vec::new();
    for (k, n) in names.iter().enumerate() {
        let (conn, rx) = Conn::test();
        let mut p = Player::new(k as i32 + 1, n.to_string(), crate::level::offline_uuid(n), conn);
        p.joined = true;
        p.x = 0.5;
        p.y = 4.0;
        p.z = 0.5;
        p.on_ground = true;
        srv.players.push(p);
        rxs.push(rx);
    }
    (srv, rxs)
}

/// 보낸 S40 사유 (JSON) 들
fn kicks(rx: &Receiver<Msg>) -> Vec<String> {
    let mut v = Vec::new();
    while let Ok(m) = rx.try_recv() {
        if let Msg::Close(b) = m {
            let mut r = crate::proto::Buf::new(&b);
            let _ = r.varint();
            v.push(r.string(32767).unwrap_or_default());
        }
    }
    v
}

fn chat(msg: &str) -> Vec<u8> {
    let mut o = Out::id(0x01);
    o.string(msg);
    o.0
}

fn c04(x: f64, y: f64, z: f64) -> Vec<u8> {
    let mut o = Out::id(0x04);
    o.f64(x).f64(y).f64(z).bool(true);
    o.0
}

// ───────── 표지판 (lm.a(ix)) ─────────

fn c12(x: i32, y: i32, z: i32, lines: [&str; 4]) -> Vec<u8> {
    let mut o = Out::id(0x12);
    o.pos(x, y, z);
    for l in lines {
        o.string(l);
    }
    o.0
}

/// 예전: 아무나 아무 표지판이나 고치고 JSON(clickEvent run_command)을 그대로 저장 → 누르는 사람이 레벨 2 명령을 돌림.
/// 정품: 놓은 사람(aln.h)만, 글은 서식 없는 글로 (fa(a.a(c())))
#[test]
fn sign_only_placer_and_plain_text() {
    let (mut srv, _rx) = with_players("sec-sign", &["a", "b"]);
    srv.world.set(1, 4, 1, 63 << 4);
    crate::tile::open_sign(&mut srv, 0, 1, 4, 1);
    let evil = r#"{"text":"go","clickEvent":{"action":"run_command","value":"/op b"}}"#;
    // b 는 놓은 사람이 아니다
    srv.handle(1, &c12(1, 4, 1, [evil, "", "", ""])).unwrap();
    let t = crate::tile::get_nbt(&srv, 1, 4, 1).unwrap();
    assert_eq!(t.str("Text1"), crate::proto::chat_json(""), "남의 표지판은 못 고친다");
    // 놓은 사람: clickEvent·§ 서식은 버리고 글만
    srv.handle(0, &c12(1, 4, 1, [evil, "\u{a7}cRed\u{a7}r!", "plain", r#"{"text":"a","extra":[{"text":"b","bold":true}]}"#])).unwrap();
    let t = crate::tile::get_nbt(&srv, 1, 4, 1).unwrap();
    assert_eq!(t.str("Text1"), crate::proto::chat_json("go"));
    assert!(!t.str("Text1").contains("clickEvent"));
    assert_eq!(t.str("Text2"), crate::proto::chat_json("Red!"));
    assert_eq!(t.str("Text3"), crate::proto::chat_json("plain"));
    assert_eq!(t.str("Text4"), crate::proto::chat_json("ab"));
    // 한 번 쓰면 끝 (다시 열어야 함)
    srv.handle(0, &c12(1, 4, 1, ["again", "", "", ""])).unwrap();
    assert_eq!(crate::tile::get_nbt(&srv, 1, 4, 1).unwrap().str("Text1"), crate::proto::chat_json("go"));
    // 눌러도 명령이 돌지 않는다
    assert!(srv.perms.op("b").is_none());
}

// ───────── 채팅 (lm.a(ie)) ─────────

#[test]
fn chat_illegal_characters_kick() {
    // 줄바꿈·탭은 normalizeSpace 가 공백으로 바꾸므로 (정품도) 통과 — 공백이 아닌 제어 문자만 걸린다
    for bad in ["hi \u{a7}4red", "a\u{1}b", "x\u{7f}"] {
        let (mut srv, rx) = with_players("sec-chat-ill", &["a"]);
        srv.handle(0, &chat(bad)).unwrap();
        assert!(srv.players[0].conn.is_closed(), "{bad:?}");
        assert!(kicks(&rx[0]).iter().any(|k| k.contains("Illegal characters in chat")));
    }
    // 보통 글·한글은 통과
    let (mut srv, _rx) = with_players("sec-chat-ok", &["a"]);
    srv.handle(0, &chat("안녕   하세요 ")).unwrap();
    assert!(!srv.players[0].conn.is_closed());
}

#[test]
fn chat_spam_kick_unless_op() {
    let (mut srv, rx) = with_players("sec-spam", &["a"]);
    for k in 0..10 {
        srv.handle(0, &chat(&format!("m{k}"))).unwrap();
    }
    assert!(!srv.players[0].conn.is_closed(), "10번 = 200 은 아직");
    srv.handle(0, &chat("m10")).unwrap();
    assert!(srv.players[0].conn.is_closed(), "11번째 (220 > 200) 에 disconnect.spam");
    assert!(kicks(&rx[0]).iter().any(|k| k.contains("disconnect.spam")));
    // 틱마다 1 씩 준다 — 20 틱 지나면 한 번 더 보낼 수 있다
    let (mut srv, _rx) = with_players("sec-spam2", &["a"]);
    for k in 0..10 {
        srv.handle(0, &chat(&format!("m{k}"))).unwrap();
    }
    for _ in 0..20 {
        crate::tick::player_tick(&mut srv, 0);
    }
    srv.handle(0, &chat("ok")).unwrap();
    assert!(!srv.players[0].conn.is_closed());
    // op 는 안 잘린다 (lx.h)
    let (mut srv, _rx) = with_players("sec-spam-op", &["a"]);
    crate::cmd::run(&mut srv, None, "op a");
    for k in 0..30 {
        srv.handle(0, &chat(&format!("m{k}"))).unwrap();
    }
    assert!(!srv.players[0].conn.is_closed());
}

// ───────── 명령 권한 (lf.a(int, String)) ─────────

#[test]
fn non_op_only_tell_help_me_trigger() {
    let (mut srv, _rx) = with_players("sec-perm", &["a"]);
    for c in ["tell", "help", "me", "trigger", "seed"] {
        assert!(crate::cmd::can_use(&srv, 0, c), "{c}");
    }
    for c in ["list", "publish", "gamemode", "give", "tp", "op", "stop", "fill", "kill"] {
        assert!(!crate::cmd::can_use(&srv, 0, c), "{c}");
    }
    // 전용 서버: seed 도 op 만
    srv.props.dedicated = true;
    assert!(!crate::cmd::can_use(&srv, 0, "seed"));
    // /publish 는 전용 서버에 없는 명령 (op 가 불러도 LAN 포트를 안 연다)
    crate::cmd::run(&mut srv, None, "op a");
    let out = crate::cmd::run(&mut srv, Some(0), "publish");
    assert!(out.iter().any(|l| l.contains("notFound")), "{out:?}");
    assert!(srv.lan().is_none());
}

#[test]
fn dedicated_host_name_is_not_op() {
    let (mut srv, _rx) = with_players("sec-host", &["Owner"]);
    srv.host = Some("Owner".into());
    srv.level.data.set("allowCommands", Tag::Byte(1));
    assert!(srv.is_op(0), "통합 서버 주인은 op");
    srv.props.dedicated = true;
    assert!(!srv.is_op(0), "전용 서버엔 주인이 없다 (오프라인 공개 서버에서 그 이름으로 들어오면 op 4 였다)");
}

#[test]
fn online_op_by_uuid_not_name() {
    let (mut srv, _rx) = with_players("sec-op-uuid", &["Notch"]);
    let mut info = crate::conn::Info::new(String::new(), 8);
    info.auth = Some(std::sync::Arc::new(crate::online::Auth { keys: crate::crypt::KeyPair::generate().unwrap(), session: String::new(), profiles: String::new() }));
    srv.info = std::sync::Arc::new(info);
    // ops.json 의 Notch 는 다른 UUID (이름을 바꾼 옛 주인) — 지금 Notch 라는 이름을 쓰는 사람은 op 가 아니다
    srv.perms.ops.push(crate::perm::OpEntry { uuid: 0x1234, name: "Notch".into(), level: 4, bypass: false });
    assert!(!srv.is_op(0));
    srv.players[0].uuid = 0x1234;
    assert!(srv.is_op(0));
}

// ───────── 이동 (lm.a(ip)) ─────────

#[test]
fn far_move_is_rejected_before_physics() {
    for creative in [false, true] {
        let (mut srv, _rx) = with_players("sec-far", &["a"]);
        if creative {
            srv.players[0].mode = 1;
        }
        let t = Instant::now();
        srv.handle(0, &c04(2.9e7, 4.0, 2.9e7)).unwrap();
        assert!(t.elapsed() < Duration::from_secs(2), "충돌 상자를 수천만 칸 돌면 안 된다: {:?}", t.elapsed());
        assert_eq!((srv.players[0].x, srv.players[0].z), (0.5, 0.5), "creative={creative}: moved too quickly 로 되돌림");
        // 크리에이티브도 한 패킷에 10칸 넘게는 못 간다
        srv.players[0].teleport_pending = None;
        srv.handle(0, &c04(40.5, 4.0, 0.5)).unwrap();
        assert_eq!(srv.players[0].x, 0.5, "creative={creative}");
    }
    let (mut srv, _rx) = with_players("sec-far2", &["a"]);
    srv.handle(0, &c04(3.1e7, 4.0, 0.5)).unwrap();
    assert!(srv.players[0].conn.is_closed(), "|x| > 3E7 → Illegal position");
    // 보통 걸음은 받는다
    let (mut srv, _rx) = with_players("sec-walk", &["a"]);
    srv.handle(0, &c04(0.7, 4.0, 0.5)).unwrap();
    assert_eq!(srv.players[0].x, 0.7);
}

#[test]
fn nan_look_kicks() {
    for (yaw, pitch) in [(f32::NAN, 0.0), (0.0, f32::INFINITY)] {
        let (mut srv, rx) = with_players("sec-nan", &["a"]);
        let mut o = Out::id(0x05);
        o.f32(yaw).f32(pitch).bool(true);
        srv.handle(0, &o.0).unwrap();
        assert!(srv.players[0].conn.is_closed());
        assert!(kicks(&rx[0]).iter().any(|k| k.contains("Invalid move packet received")));
        assert!(srv.players[0].yaw.is_finite());
    }
}

/// 벽 안으로 (moveEntity 가 막는 자리) 가겠다고 하면 「moved wrongly」 → 되돌림 (정품 lm.a(ip) 254-271)
#[test]
fn noclip_into_wall_is_reset() {
    let (mut srv, _rx) = with_players("sec-noclip", &["a"]);
    for y in 4..=6 {
        for z in -1..=1 {
            srv.world.set(1, y, z, 1 << 4);
        }
    }
    srv.handle(0, &c04(1.5, 4.0, 0.5)).unwrap();
    assert_eq!(srv.players[0].x, 0.5, "돌 속으로는 못 들어간다");
    assert!(srv.players[0].teleport_pending.is_some(), "S08 로 되돌림");
}

// ───────── 크리에이티브 C10 (lm.a(iw)) ─────────

#[test]
fn creative_drop_is_rate_limited() {
    let (mut srv, _rx) = with_players("sec-drop", &["a"]);
    srv.players[0].mode = 1;
    let before = srv.entities.len();
    for _ in 0..50 {
        let mut o = Out::id(0x10);
        o.i16(-1).slot(Some(&Item::new(1, 64, 0)));
        srv.handle(0, &o.0).unwrap();
    }
    assert_eq!(srv.entities.len() - before, 10, "m < 200, 버릴 때마다 +20 → 한 틱에 10개");
    // 손상값 음수는 무효 (zx.i() >= 0)
    let mut o = Out::id(0x10);
    o.i16(36).slot(Some(&Item::new(1, 1, -5)));
    srv.handle(0, &o.0).unwrap();
    assert!(srv.players[0].inv.main[0].is_none());
}

// ───────── 명령 블록 (lm.a(im) MC|AdvCdm) ─────────

#[test]
fn adv_cdm_respects_enable_command_block() {
    let (mut srv, rx) = with_players("sec-advcdm", &["a"]);
    crate::cmd::run(&mut srv, None, "op a");
    srv.players[0].mode = 1;
    srv.world.set(2, 4, 2, 137 << 4);
    srv.props.command_blocks = false;
    let mut d = Out::default();
    d.u8(0).i32(2).i32(4).i32(2).string("say hi").bool(true);
    let mut o = Out::id(0x17);
    o.string("MC|AdvCdm").bytes(&d.0);
    srv.handle(0, &o.0).unwrap();
    assert!(crate::tile::get_nbt(&srv, 2, 4, 2).is_none_or(|t| t.str("Command").is_empty()), "명령 블록 꺼짐이면 못 고친다");
    drop(rx);
}

// ───────── NBT (dw NBTSizeTracker 2097152) ─────────

fn nbt_root(body: &[u8]) -> Vec<u8> {
    let mut v = vec![10, 0, 0];
    v.extend_from_slice(body);
    v.push(0);
    v
}

#[test]
fn nbt_list_of_end_bomb_rejected() {
    // 목록 종류 0(End) 개수 백만 — 예전엔 0바이트에서 태그 백만 개(수십 MB)를 만들었다. 정품: Missing type on ListTag
    let mut b = vec![9, 0, 1, b'x', 0];
    b.extend_from_slice(&1_000_000i32.to_be_bytes());
    let t = Instant::now();
    assert!(crate::nbt::read_net(&nbt_root(&b)).is_err());
    // 목록 안의 목록 (각 5바이트 머리) 폭탄: 바깥 40만 × 안쪽 0개짜리 — 296/8 + 32/8 = 41 바이트씩 세어 2 MiB 를 넘김
    let n = 400_000;
    let mut b = vec![9, 0, 1, b'y', 9];
    b.extend_from_slice(&(n as i32).to_be_bytes());
    for _ in 0..n {
        b.push(1);
        b.extend_from_slice(&0i32.to_be_bytes());
    }
    let e = crate::nbt::read_net(&nbt_root(&b)).unwrap_err();
    assert!(e.to_string().contains("too big"), "{e}");
    assert!(t.elapsed() < Duration::from_secs(5));
    // 보통 아이템 NBT 는 그대로
    let mut c = crate::nbt::Compound::new();
    c.set("ench", Tag::List(10, vec![]));
    c.set("RepairCost", Tag::Int(3));
    let mut o = Out::default();
    o.slot(Some(&Item { id: 276, count: 1, damage: 0, tag: Some(c.clone()) }));
    assert_eq!(crate::proto::Buf::new(&o.0).slot().unwrap().unwrap().tag, Some(c));
    // 파일 읽기(dw.a, 상한 없음)는 예전 그대로
    assert!(crate::nbt::read(&nbt_root(&b)).is_ok());
}

// ───────── 프레임 (ei PacketDecompressor) ─────────

#[test]
fn zlib_bomb_is_bounded() {
    use std::io::Write;
    // 64 MiB 0 을 압축하면 ~64 KiB — 선언 길이는 300
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
    let zero = vec![0u8; 1 << 20];
    for _ in 0..64 {
        z.write_all(&zero).unwrap();
    }
    let comp = z.finish().unwrap();
    let mut inner = Vec::new();
    crate::proto::put_varint(&mut inner, 300);
    inner.extend_from_slice(&comp);
    let mut f = Vec::new();
    crate::proto::put_varint(&mut f, inner.len() as i32);
    f.extend_from_slice(&inner);
    let t = Instant::now();
    assert!(crate::proto::read_packet(&mut &f[..], 256).is_err());
    assert!(t.elapsed() < Duration::from_millis(500), "선언 길이(300)+1 바이트만 푼다: {:?}", t.elapsed());
    // 프레임 길이만 크게 말하고 몸은 안 보내면 — 미리 2 MiB 를 잡지 않고 끊김 오류
    let mut f = Vec::new();
    crate::proto::put_varint(&mut f, 2 * 1024 * 1024);
    f.extend_from_slice(&[1, 2, 3]);
    assert_eq!(crate::proto::read_packet(&mut &f[..], -1).unwrap_err().kind(), std::io::ErrorKind::UnexpectedEof);
}

// ───────── 보낼 큐 (클라가 안 읽음) ─────────

#[test]
fn out_queue_cap_closes() {
    let (conn, rx) = Conn::test();
    let chunk = std::sync::Arc::new(vec![0u8; 1 << 20]);
    for _ in 0..(crate::conn::OUT_QUEUE_MAX >> 20) + 4 {
        conn.send_parts(vec![0x21], vec![chunk.clone()]);
    }
    assert!(conn.is_closed(), "상한을 넘으면 끊는다");
    assert!(conn.queued_bytes() <= crate::conn::OUT_QUEUE_MAX);
    drop(rx);
}

// ───────── 아무 바이트 (패킷 처리 패닉·멈춤 찾기) ─────────

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
    fn pick<T: Copy>(&mut self, v: &[T]) -> T {
        v[self.below(v.len() as u64) as usize]
    }
    fn i32s(&mut self) -> i32 {
        let n = self.next() as i32;
        self.pick(&[0, 1, -1, 2, 5, 8, 9, 35, 36, 44, 45, 46, 64, 127, 128, 255, 256, -999, 32767, -32768, i32::MAX, i32::MIN, n])
    }
    fn f64s(&mut self) -> f64 {
        let n = (self.below(2000) as f64 - 1000.0) / 10.0;
        self.pick(&[0.0, 0.5, 4.0, -1.0, 1e9, -1e9, 3.0e7, f64::NAN, f64::INFINITY, -0.0, 255.0, 256.0, n])
    }
}

fn item(r: &mut Rng) -> Option<Item> {
    if r.below(4) == 0 {
        return None;
    }
    let n = r.next() as i16;
    let id = r.pick(&[1i16, 2, 54, 63, 137, 261, 262, 276, 323, 326, 327, 339, 345, 346, 383, 384, 386, 387, 397, 399, 401, 403, 425, 0, -5, 4000, 32767, n]);
    let mut it = Item::new(id, r.i32s() as i8, r.i32s() as i16);
    if r.below(3) == 0 {
        let mut c = crate::nbt::Compound::new();
        c.set("pages", Tag::List(8, (0..r.below(4)).map(|_| Tag::Str("x".repeat(r.below(300) as usize))).collect()));
        c.set("BlockEntityTag", Tag::Compound({
            let mut b = crate::nbt::Compound::new();
            b.set("x", Tag::Int(r.i32s()));
            b.set("Command", Tag::Str("op a".into()));
            b
        }));
        c.set("Explosion", Tag::Compound(crate::nbt::Compound::new()));
        c.set("SkullOwner", Tag::Str("a".into()));
        it.tag = Some(c);
    }
    Some(it)
}

/// 정품 패킷 모양 + 이상한 값 하나 (번호·칸·창·좌표·아이템)
fn shaped(r: &mut Rng, id: i32) -> Vec<u8> {
    let mut o = Out::id(id);
    let near = |r: &mut Rng| (r.below(9) as i32 - 4, r.below(8) as i32, r.below(9) as i32 - 4);
    match id {
        0x00 => {
            o.varint(r.i32s());
        }
        0x01 => {
            o.string(r.pick(&["/give a 1 64", "/gamemode 1", "/help 99999", "/me x", "/tell a hi", "/trigger x set 1", "/list", "hello", "/", "/ ", "/seed"]));
        }
        0x02 => {
            let a = r.below(4) as i32;
            o.varint(r.pick(&[1, 2, 3, 0, -1, 9999, i32::MAX])).varint(a);
            if a == 2 {
                o.f32(r.f64s() as f32).f32(r.f64s() as f32).f32(r.f64s() as f32);
            }
        }
        0x03 => {
            o.bool(r.below(2) == 0);
        }
        0x04 | 0x06 => {
            o.f64(r.f64s()).f64(r.f64s()).f64(r.f64s());
            if id == 0x06 {
                o.f32(r.f64s() as f32).f32(r.f64s() as f32);
            }
            o.bool(r.below(2) == 0);
        }
        0x05 => {
            o.f32(r.f64s() as f32).f32(r.f64s() as f32).bool(true);
        }
        0x07 => {
            let (x, y, z) = if r.below(3) == 0 { (r.i32s(), r.i32s(), r.i32s()) } else { near(r) };
            o.u8(r.below(9) as u8).pos(x, y, z).u8(r.below(8) as u8);
        }
        0x08 => {
            let (x, y, z) = if r.below(4) == 0 { (r.i32s(), r.i32s(), r.i32s()) } else { near(r) };
            o.pos(x, y, z).u8(r.pick(&[0, 1, 2, 3, 4, 5, 6, 255])).slot(item(r).as_ref()).u8(r.below(256) as u8).u8(r.below(17) as u8).u8(r.below(17) as u8);
        }
        0x09 => {
            o.i16(r.i32s() as i16);
        }
        0x0B => {
            o.varint(r.i32s()).varint(r.below(9) as i32).varint(r.i32s());
        }
        0x0C => {
            o.f32(r.f64s() as f32).f32(r.f64s() as f32).u8(r.below(4) as u8);
        }
        0x0D => {
            o.u8(r.below(4) as u8);
        }
        0x0E => {
            o.u8(r.below(4) as u8).i16(r.i32s() as i16).u8(r.below(12) as u8).i16(r.below(5) as i16).u8(r.below(8) as u8).slot(item(r).as_ref());
        }
        0x0F => {
            o.u8(r.below(4) as u8).i16(r.below(5) as i16).bool(r.below(2) == 0);
        }
        0x10 => {
            o.i16(r.pick(&[-1, 0, 1, 5, 9, 36, 44, 45, 46, -999, 32767])).slot(item(r).as_ref());
        }
        0x11 => {
            o.u8(r.below(4) as u8).i8(r.i32s() as i8);
        }
        0x12 => {
            let (x, y, z) = near(r);
            o.pos(x, y, z);
            for _ in 0..4 {
                o.string(r.pick(&["", "x", r#"{"text":"a","clickEvent":{"action":"run_command","value":"/op a"}}"#, "[1,2", "\u{a7}k"]));
            }
        }
        0x13 => {
            o.u8(r.below(256) as u8).f32(r.f64s() as f32).f32(r.f64s() as f32);
        }
        0x14 => {
            o.string(r.pick(&["/", "/t", "/give @a ", "/scoreboard players set ", "/tp ", "/execute @e ~ ~ ~ ", "a"]));
            o.bool(r.below(2) == 0);
            if r.below(2) == 0 {
                let (x, y, z) = near(r);
                o.pos(x, y, z);
            }
        }
        0x15 => {
            o.string("en_US").i8(r.i32s() as i8).i8(r.below(3) as i8).bool(true).u8(r.below(256) as u8);
        }
        0x16 => {
            o.varint(r.below(4) as i32);
        }
        0x17 => {
            let ch = r.pick(&["MC|BEdit", "MC|BSign", "MC|TrSel", "MC|AdvCdm", "MC|AutoCmd", "MC|Beacon", "MC|ItemName", "MC|Brand", "REGISTER", "gesshoku:net", "gesshoku:v5", "gesshoku:policy", "MC|PickItem", "MC|Struct"]);
            o.string(ch);
            let mut d = Out::default();
            match r.below(4) {
                0 => {
                    d.slot(item(r).as_ref());
                }
                1 => {
                    d.i32(r.i32s()).i32(r.i32s());
                }
                2 => {
                    d.u8(r.below(3) as u8).i32(r.i32s()).i32(r.i32s()).i32(r.i32s()).string("say x").bool(true);
                }
                _ => {
                    for _ in 0..r.below(64) {
                        d.u8(r.next() as u8);
                    }
                }
            }
            o.bytes(&d.0);
        }
        0x18 => {
            o.i64(r.next() as i64).i64(r.next() as i64);
        }
        0x19 => {
            o.string("hash").varint(r.below(5) as i32);
        }
        _ => {}
    }
    // 끝을 자르거나 덧붙인다
    match r.below(6) {
        0 if o.0.len() > 1 => {
            let n = 1 + r.below(o.0.len() as u64 - 1) as usize;
            o.0.truncate(n);
        }
        1 => {
            for _ in 0..r.below(16) {
                o.0.push(r.next() as u8);
            }
        }
        _ => {}
    }
    o.0
}

#[test]
fn fuzz_play_packets_no_panic_no_hang() {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let mut r = Rng(0x15_5EC_2026);
    let mut panics: Vec<(i32, String, Vec<u8>)> = Vec::new();
    let mut slow: Vec<(i32, Duration, Vec<u8>)> = Vec::new();
    let ids: Vec<i32> = (0x00..=0x19).collect();
    for round in 0..24 {
        let (mut srv, rxs) = with_players(&format!("sec-fuzz{round}"), &["a", "b"]);
        // 상자·표지판·명령 블록·화로를 곁에
        srv.world.set(1, 4, 1, 54 << 4);
        srv.world.set(-1, 4, 1, 61 << 4);
        srv.world.set(1, 4, -1, 63 << 4);
        srv.world.set(-1, 4, -1, 137 << 4);
        srv.players[0].mode = (round % 4) as i32;
        crate::cmd::run(&mut srv, None, if round % 2 == 0 { "op a" } else { "deop a" });
        for _ in 0..1500 {
            let id = r.pick(&ids);
            let pkt = if r.below(5) == 0 {
                let mut v = Out::id(id).0;
                for _ in 0..r.below(40) {
                    v.push(r.next() as u8);
                }
                v
            } else {
                shaped(&mut r, id)
            };
            let who = r.below(2) as usize;
            if who >= srv.players.len() {
                continue;
            }
            crate::tick::set_packet_phase(true);
            let t = Instant::now();
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| srv.handle(who, &pkt)));
            crate::tick::set_packet_phase(false);
            let el = t.elapsed();
            if el > Duration::from_millis(250) {
                slow.push((id, el, pkt.clone()));
            }
            if let Err(e) = res {
                let msg = e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
                panics.push((id, msg, pkt.clone()));
                break;
            }
            // 가끔 틱을 돌린다 (창 닫힘·예약 틱)
            if r.below(50) == 0 {
                for i in 0..srv.players.len() {
                    crate::tick::player_tick(&mut srv, i);
                }
            }
            // 내보내진 사람은 되살린다 (계속 두드리게)
            for p in srv.players.iter_mut() {
                if p.conn.is_closed() {
                    let (c, rx) = Conn::test();
                    std::mem::forget(rx);
                    p.conn = c;
                }
            }
        }
        drop(rxs);
    }
    std::panic::set_hook(prev);
    for (id, m, p) in &panics {
        eprintln!("[fuzz] 패닉 0x{id:02X}: {m} — {:02X?}", &p[..p.len().min(64)]);
    }
    for (id, el, p) in &slow {
        eprintln!("[fuzz] 느림 0x{id:02X}: {el:?} — {:02X?}", &p[..p.len().min(64)]);
    }
    assert!(panics.is_empty(), "패닉 {} 건", panics.len());
    assert!(slow.is_empty(), "250ms 넘은 패킷 {} 건", slow.len());
}
