//! 서버 버전 (isrv 버전 사슬): 1.8.9 를 바탕으로 1.7.10 · 1.12.2 서버를 차이만 더해 만든다.
//! 서버 버전은 띄울 때 한 번 정해지고(server.properties 의 `eklise-version`, 기본 1.8.9) 실행 중엔 바뀌지 않는다.
//! 그 버전 정품 클라이언트가 바로 붙는다. 다른 버전 클라이언트를 한 서버에 받는 변환층은 나중 일.
//! 레인: s1710 (1.7.10) · s1122 (1.12.2) · srvmerge (두 갈래를 이 한 틀로 합침). 설계: docs/lanes/isrv-versions.md
//!
//! 버전마다 다른 것은 **모두 여기 `SrvVer` 메서드로** 고른다 — conn.rs·server.rs 는 부르기만 한다:
//! - 핸드셰이크: [`SrvVer::protocol`]·[`SrvVer::name`] (상태 핑), [`SrvVer::outdated`] (번호가 다를 때 거절 문구 JSON)
//! - 로그인: [`SrvVer::enc_request`]·[`SrvVer::enc_response`] (암호화 패킷 형식), [`SrvVer::has_compression`]
//! - 놀이 와이어: [`SrvVer::wire`] → 보내기 [`WireDown`] (1.8.9 본문 → 그 버전) · 받기 [`WireUp`] (그 버전 → 1.8.9 본문)
//! - 등록표·규칙: `has_command`·`has_rule`·`has_block`·`has_item`·`has_entity`·`chat_max` …
//!
//! 서버 속(월드·엔티티·명령)은 늘 1.8.9 본문을 쓰고, 버전 차이 규칙(1.9 전투 등)은 `current()`·`props.ver` 갈래로 둔다.
//! 새 버전(1.16.5 · 1.20.4 · 1.21 · 26.x)은 ① 이 enum 에 한 줄 ② 아래 match 마다 한 갈래 ③ `vNNNN/` 모듈에 와이어 번역기
//! (`WireDown`·`WireUp` 구현) 를 더하면 conn.rs 는 손대지 않고 붙는다.

use std::io;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SrvVer {
    V1_7_10,
    #[default]
    V1_8_9,
    V1_12_2,
    /// ---- s1165 ---- 1.16.5 (754): 1.12.2 갈래 위에 사슬로 (와이어 = v1122 번역기 뒤에 v1165 번역기, 게임 규칙 = 1.12.2 것)
    V1_16_5,
}

impl SrvVer {
    pub const ALL: [SrvVer; 4] = [SrvVer::V1_7_10, SrvVer::V1_8_9, SrvVer::V1_12_2, SrvVer::V1_16_5];
    pub fn protocol(self) -> i32 {
        match self { Self::V1_7_10 => 5, Self::V1_8_9 => 47, Self::V1_12_2 => 340, Self::V1_16_5 => 754 }
    }
    pub fn name(self) -> &'static str {
        match self { Self::V1_7_10 => "1.7.10", Self::V1_8_9 => "1.8.9", Self::V1_12_2 => "1.12.2", Self::V1_16_5 => "1.16.5" }
    }
    pub fn from_name(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|v| v.name() == s.trim())
    }
    /// ---- s1165 ---- 1.9 이후 규칙(1.9 전투·보조손·1.12 블록/아이템 표 …)을 쓰는 버전인가 — 1.12.2 와 그 사슬 위(1.16.5)
    #[inline]
    pub fn v19(self) -> bool {
        self >= Self::V1_12_2
    }
    /// ---- isdpack ---- 데이터팩(`<세계>/datapacks`, 1.13 FunctionManager·TagManager·RecipeManager·LootTables …)을 쓰는 버전 (1.13 이상)
    #[inline]
    pub fn datapacks(self) -> bool {
        self >= Self::V1_16_5
    }
    /// ---- s1165b ---- 청크 보내기 반지름 = 시야 + 이 값. 1.14+ zs ChunkMap.a(int) setViewDistance: `B = clamp(시야 + 1, 3, 33)`,
    /// 체스판 거리 ≤ B 인 청크를 보낸다 (시야 4 → 11×11 = 121). 1.8.9 이하·1.12.2 는 시야 그대로 (0)
    #[inline]
    pub fn chunk_send_extra(self) -> i32 {
        match self {
            Self::V1_16_5 => 1,
            _ => 0,
        }
    }
    /// ---- isdpack ---- 이 버전의 데이터팩 pack_format (SharedConstants getPackVersion: 1.13–1.14.4 = 4, 1.15 = 5, 1.16.2–1.16.5 = 6)
    pub fn pack_format(self) -> i32 {
        match self {
            Self::V1_16_5 => 6,
            _ => 0,
        }
    }
}

// ───────── 와이어 번역 (놀이 상태) ─────────

/// 보내는 쪽 번역기 (연결마다 하나, 쓰기 스레드가 들고 있음 — 상태가 있어도 된다)
pub trait WireDown: Send {
    /// 서버가 만든 1.8.9 놀이 패킷 본문(id 포함) → 그 버전 패킷 0개 이상
    fn down(&mut self, body18: &[u8]) -> Vec<Vec<u8>>;
}

/// 받는 쪽 번역기 (연결마다 하나, 읽기 스레드)
pub trait WireUp: Send {
    /// 받은 그 버전 패킷 본문 → 1.8.9 본문. `Ok(None)` = 버림(서버가 몰라도 되는 패킷), `Err` = 형식이 틀려 정품처럼 끊음
    fn up(&mut self, body: &[u8]) -> io::Result<Option<Vec<u8>>>;
}

impl WireDown for crate::v1710::Down {
    fn down(&mut self, body18: &[u8]) -> Vec<Vec<u8>> {
        crate::v1710::Down::down(self, body18)
    }
}

/// 1.7.10 받기는 상태가 없다 (v1710::up 한 함수)
struct Up1710;
impl WireUp for Up1710 {
    fn up(&mut self, body: &[u8]) -> io::Result<Option<Vec<u8>>> {
        crate::v1710::up(body)
    }
}

impl WireDown for crate::v1122::wire::S2c {
    fn down(&mut self, body18: &[u8]) -> Vec<Vec<u8>> {
        self.out(body18)
    }
}

impl WireUp for crate::v1122::wire::C2s {
    fn up(&mut self, body: &[u8]) -> io::Result<Option<Vec<u8>>> {
        Ok(self.inbound(body))
    }
}

/// 한 연결의 번역기 짝 (보내기·받기). 1.8.9 는 번역이 없다
pub type Wire = (Box<dyn WireDown>, Box<dyn WireUp>);

impl SrvVer {
    /// 놀이 상태 와이어 번역기 짝. `None` = 1.8.9 그대로 (번역 없음 — 기본 서버는 바이트 하나 안 바뀜)
    pub fn wire(self) -> Option<Wire> {
        match self {
            Self::V1_7_10 => Some((Box::new(crate::v1710::Down::new()), Box::new(Up1710))),
            Self::V1_8_9 => None,
            Self::V1_12_2 => Some((Box::new(crate::v1122::wire::S2c::new()), Box::new(crate::v1122::wire::C2s::new()))),
            // ---- s1165 ---- 1.8.9 → (v1122 S2c) → 1.12.2 → (v1165 S2c) → 1.16.5, 받기는 그 반대 사슬
            Self::V1_16_5 => Some(crate::v1165::wire::pair()),
        }
    }

    /// 핸드셰이크 번호가 이 서버와 다를 때 Login Start 를 기다리지 않고 보낼 Disconnect 사유 (JSON). 같으면 `None`.
    /// 1.8.9 ln.a(jc) · 1.7.10 nl.a(jp): 글 "Outdated server! I'm still on {v}" / "Outdated client! Please use {v}".
    /// 1.12.2 pb.a(jc): 번역 문장 multiplayer.disconnect.outdated_server / outdated_client (인자 "1.12.2")
    pub fn outdated(self, client_protocol: i32) -> Option<String> {
        let want = self.protocol();
        if client_protocol == want {
            return None;
        }
        let newer = client_protocol > want;
        let v = self.name();
        Some(match self {
            Self::V1_7_10 | Self::V1_8_9 => crate::proto::chat_json(&if newer { format!("Outdated server! I'm still on {v}") } else { format!("Outdated client! Please use {v}") }),
            // 1.16.5 ServerHandshakePacketListenerImpl(adw?)도 같은 번역 키 + 버전 이름 (미확인: 난독 이름)
            Self::V1_12_2 | Self::V1_16_5 => crate::proto::translate_json(if newer { "multiplayer.disconnect.outdated_server" } else { "multiplayer.disconnect.outdated_client" }, &[v]),
        })
    }

    /// 로그인 S01 Encryption Request 본문 (서버 ID, 공개키 DER, 검증 토큰). 1.8.9·1.12.2 는 varint 길이, 1.7.10 jt 는 short 길이
    pub fn enc_request(self, server_id: &str, key: &[u8], token: &[u8]) -> Vec<u8> {
        match self {
            Self::V1_7_10 => crate::v1710::login_enc_req(server_id, key, token),
            Self::V1_8_9 | Self::V1_12_2 | Self::V1_16_5 => {
                let mut o = crate::proto::Out::id(0x01);
                o.string(server_id);
                o.varint(key.len() as i32).bytes(key);
                o.varint(token.len() as i32).bytes(token);
                o.0
            }
        }
    }

    /// 로그인 C01 Encryption Response (id 뒤) → (암호화된 공유키, 암호화된 토큰). 1.7.10 jx 는 short 길이
    pub fn enc_response(self, b: &mut crate::proto::Buf) -> io::Result<(Vec<u8>, Vec<u8>)> {
        match self {
            Self::V1_7_10 => crate::v1710::login_enc_resp(b),
            Self::V1_8_9 | Self::V1_12_2 | Self::V1_16_5 => {
                let n = b.varint()?;
                let s = b.take(n.max(0) as usize)?.to_vec();
                let n = b.varint()?;
                Ok((s, b.take(n.max(0) as usize)?.to_vec()))
            }
        }
    }

    /// 압축 단계(로그인 S03 Set Compression)가 있나. 1.7 ej 파이프라인에는 없다
    pub fn has_compression(self) -> bool {
        !matches!(self, Self::V1_7_10)
    }

    /// C01 채팅 글 최대 길이 (1.8.9 ix·1.7.10: 100, 1.12.2 la: 256)
    pub fn chat_max(self) -> usize {
        match self {
            Self::V1_12_2 | Self::V1_16_5 => 256,
            Self::V1_7_10 | Self::V1_8_9 => 100,
        }
    }
}

// ───────── 지금 서버 스레드의 버전 ─────────
// 등록표 찾기(block_by_name·item_by_name)·게임 규칙 읽기처럼 `Server` 를 안 받는 깊은 함수가 버전을 볼 수 있게,
// 서버 스레드가 시작할 때 한 번 넣는다 (스레드마다 — 한 프로세스에 버전이 다른 서버 여럿이 떠도 섞이지 않는다).
// 넣지 않은 스레드(작업 스레드·시험)는 1.8.9.
thread_local! {
    static CURRENT: std::cell::Cell<SrvVer> = const { std::cell::Cell::new(SrvVer::V1_8_9) };
}

/// 이 스레드의 서버 버전 (서버 스레드가 아니면 1.8.9)
#[inline]
pub fn current() -> SrvVer {
    CURRENT.with(|c| c.get())
}

/// 서버 스레드 시작 때 한 번 (server.rs)
pub fn set_current(v: SrvVer) {
    CURRENT.with(|c| c.set(v));
}

thread_local! {
    static INTERNAL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// 모드 API 처럼 서버가 속으로 부르는 명령: 그 버전 명령표(`has_command`)를 보지 않는다 (모드 ABI 는 늘 1.8.9)
pub fn internal<T>(f: impl FnOnce() -> T) -> T {
    let old = INTERNAL.with(|c| c.replace(true));
    let r = f();
    INTERNAL.with(|c| c.set(old));
    r
}

/// 지금 속 명령 중인지
pub fn in_internal() -> bool {
    INTERNAL.with(|c| c.get())
}

/// 1.8.9 adk GameRules 에만 있는 규칙 (1.7.10 agy 는 doFireTick·mobGriefing·keepInventory·doMobSpawning·doMobLoot·doTileDrops·
/// commandBlockOutput·naturalRegeneration·doDaylightCycle 아홉 개). 1.7 에서는 이 규칙들이 없어 정품 1.7 동작(= 1.8 기본값과 같은 뜻)으로 고정
pub const RULES_18_ONLY: &[&str] = &["doEntityDrops", "logAdminCommands", "showDeathMessages", "randomTickSpeed", "sendCommandFeedback", "reducedDebugInfo"];
/// ---- isrv12c ---- 1.9~1.12 amr 에 생긴 규칙
pub const RULES_112_ONLY: &[&str] = &[
    "spectatorsGenerateChunks", "spawnRadius", "disableElytraMovementCheck", "maxEntityCramming", "doWeatherCycle",
    "doLimitedCrafting", "maxCommandChainLength", "announceAdvancements", "gameLoopFunction",
];

/// 1.8.9 명령 관리자에만 있는 명령 (1.7.10 bl 등록에 없음)
/// ---- isrv12 ---- 1.9~1.12 에 생긴 명령 중 isrv 에 있는 것
pub const COMMANDS_112_ONLY: &[&str] = &["locate", "advancement", "recipe", "function", "reload", "stopsound", "teleport"];
/// ---- iscmd ---- 1.12.2 에서 빠진 명령 (dh 등록표 대조)
pub const COMMANDS_PRE112_ONLY: &[&str] = &["achievement"];
/// ---- isdpack ---- 1.13+ 서버에만 있는 명령 (데이터팩) — 1.13 디스패처(iscmd)가 붙기 전 옛 명령 길에 임시로 건 것
pub const COMMANDS_113_ONLY: &[&str] = &["datapack"];
pub const COMMANDS_18_ONLY: &[&str] = &["blockdata", "clone", "entitydata", "execute", "fill", "particle", "replaceitem", "stats", "testforblocks", "title", "trigger", "worldborder"];

impl SrvVer {
    /// 이 버전 서버에 그 명령이 있나 (1.12.2 는 s1122 가 채운다)
    pub fn has_command(self, name: &str) -> bool {
        match self {
            Self::V1_7_10 => !COMMANDS_18_ONLY.contains(&name) && !COMMANDS_112_ONLY.contains(&name) && !COMMANDS_113_ONLY.contains(&name),
            Self::V1_8_9 => !COMMANDS_112_ONLY.contains(&name) && !COMMANDS_113_ONLY.contains(&name),
            // ---- iscmd ---- 1.12.2 dh 등록표에 achievement(1.8 p) 가 없다 (1.12 에서 발전 과제로 바뀜, 1.16 도 없음)
            Self::V1_12_2 => !COMMANDS_PRE112_ONLY.contains(&name) && !COMMANDS_113_ONLY.contains(&name),
            Self::V1_16_5 => !COMMANDS_PRE112_ONLY.contains(&name),
        }
    }
    /// ---- iscmd ---- 명령 문법이 brigadier(1.13+)인가. 정품은 서버 버전 하나로 정한다 (1.13 부터 Commands 디스패처,
    /// 1.12 까지 CommandHandler) — 접속한 클라 버전과 상관없다. 1.13 이상 SrvVer 갈래가 생기면 저절로 참
    pub fn brigadier(self) -> bool {
        self > Self::V1_12_2
    }
    /// 이 버전에 그 게임 규칙이 있나
    pub fn has_rule(self, name: &str) -> bool {
        match self {
            Self::V1_7_10 => !RULES_18_ONLY.contains(&name) && !RULES_112_ONLY.contains(&name),
            Self::V1_8_9 => !RULES_112_ONLY.contains(&name),
            Self::V1_12_2 | Self::V1_16_5 => true,
        }
    }
    /// 이 버전에 그 블록 상태가 있나 (id, meta). 1.7.10 aji 등록(최대 175) + 메타 차이.
    /// v5 모드 블록(256 이상)은 모드 쪽 등록이라 버전과 무관하게 있다.
    pub fn has_block(self, id: u16, meta: u8) -> bool {
        match self {
            Self::V1_7_10 => !matches!((id, meta), (165..=169 | 176..=197, _) | (1, 1..=6) | (19, 1)),
            Self::V1_8_9 => true,
            Self::V1_12_2 | Self::V1_16_5 => true,
        }
    }
    /// 이 버전에 그 아이템이 있나. 1.7.10 adb 등록에 없는 1.8 번호: 409~416 프리즈머린·토끼·갑옷 거치대, 423·424 양고기,
    /// 425 현수막, 427~431 문, 블록 아이템 165~169·176~197 (클라 src/ver/compat.rs item_from_mod 와 같은 표). 돌 변종·젖은 스펀지는 손상값.
    pub fn has_item(self, id: i32, damage: i32) -> bool {
        match self {
            Self::V1_7_10 => !matches!(id, 409..=416 | 423 | 424 | 425 | 427..=431 | 165..=169 | 176..=197) && !(id == 1 && damage != 0) && !(id == 19 && damage == 1),
            Self::V1_8_9 => true,
            Self::V1_12_2 | Self::V1_16_5 => true,
        }
    }
    /// 이 버전에 그 엔티티 종류(1.8 pm EntityList 번호)가 있나. 1.8 에만: 30 갑옷 거치대, 67 엔더마이트, 68 수호자, 101 토끼
    pub fn has_entity(self, kind: i32) -> bool {
        match self {
            // ---- mob1165 ---- 200 부터는 1.16.5 몹 (mob/m16.rs) — 그 서버에만
            Self::V1_7_10 => !matches!(kind, 30 | 67 | 68 | 101) && kind < 200,
            Self::V1_8_9 | Self::V1_12_2 => kind < 200,
            Self::V1_16_5 => true,
        }
    }
    /// 이 버전에 그 엔티티 이름(/summon 문자열 ID)이 있나
    pub fn has_entity_name(self, name: &str) -> bool {
        match self {
            Self::V1_7_10 => !matches!(name, "ArmorStand" | "Endermite" | "Guardian" | "Rabbit"),
            Self::V1_8_9 => true,
            Self::V1_12_2 | Self::V1_16_5 => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names() {
        for v in SrvVer::ALL {
            assert_eq!(SrvVer::from_name(v.name()), Some(v));
        }
        assert_eq!(SrvVer::default(), SrvVer::V1_8_9);
    }
    #[test]
    fn handshake_refusals() {
        for v in SrvVer::ALL {
            assert_eq!(v.outdated(v.protocol()), None);
        }
        assert_eq!(SrvVer::V1_8_9.outdated(5).as_deref(), Some(r#"{"text":"Outdated client! Please use 1.8.9"}"#));
        assert_eq!(SrvVer::V1_8_9.outdated(340).as_deref(), Some(r#"{"text":"Outdated server! I'm still on 1.8.9"}"#));
        assert_eq!(SrvVer::V1_7_10.outdated(47).as_deref(), Some(r#"{"text":"Outdated server! I'm still on 1.7.10"}"#));
        let j: serde_json::Value = serde_json::from_str(&SrvVer::V1_12_2.outdated(47).unwrap()).unwrap();
        assert_eq!(j["translate"], "multiplayer.disconnect.outdated_client");
        assert_eq!(j["with"][0], "1.12.2");
        assert!(SrvVer::V1_8_9.wire().is_none() && SrvVer::V1_7_10.wire().is_some() && SrvVer::V1_12_2.wire().is_some());
        assert!(!SrvVer::V1_7_10.has_compression() && SrvVer::V1_12_2.has_compression());
        // ---- s1165 ---- 1.16.5: 754, 번역 거부 글, 1.12 와 같은 varint 암호 요청
        let j: serde_json::Value = serde_json::from_str(&SrvVer::V1_16_5.outdated(340).unwrap()).unwrap();
        assert_eq!(j["translate"], "multiplayer.disconnect.outdated_client");
        assert_eq!(j["with"][0], "1.16.5");
        assert_eq!(SrvVer::from_name("1.16.5"), Some(SrvVer::V1_16_5));
        assert_eq!(SrvVer::V1_16_5.protocol(), 754);
        assert!(SrvVer::V1_16_5.wire().is_some() && SrvVer::V1_16_5.has_compression() && SrvVer::V1_16_5.v19() && !SrvVer::V1_8_9.v19());
        // 암호화 요청: 1.8/1.12 varint 길이, 1.7 short 길이
        let r = SrvVer::V1_8_9.enc_request("", &[1, 2, 3], &[9; 4]);
        assert_eq!(r, vec![0x01, 0, 3, 1, 2, 3, 4, 9, 9, 9, 9]);
        assert_eq!(SrvVer::V1_12_2.enc_request("", &[1, 2, 3], &[9; 4]), r);
        assert_eq!(SrvVer::V1_7_10.enc_request("", &[1, 2, 3], &[9; 4]), vec![0x01, 0, 0, 3, 1, 2, 3, 0, 4, 9, 9, 9, 9]);
        let body = [3u8, 7, 7, 7, 2, 5, 5];
        assert_eq!(SrvVer::V1_8_9.enc_response(&mut crate::proto::Buf::new(&body)).unwrap(), (vec![7, 7, 7], vec![5, 5]));
    }
    #[test]
    fn v1710_tables() {
        let v = SrvVer::V1_7_10;
        assert!(!v.has_command("title") && !v.has_command("fill") && v.has_command("setblock") && v.has_command("tellraw"));
        assert!(SrvVer::V1_8_9.has_command("title"));
        assert!(!v.has_block(165, 0) && !v.has_block(1, 1) && v.has_block(1, 0) && v.has_block(175, 5) && v.has_block(170, 0) && !v.has_block(176, 0) && v.has_block(300, 0));
        assert!(!v.has_item(425, 0) && !v.has_item(1, 3) && v.has_item(1, 0) && v.has_item(276, 0) && !v.has_item(19, 1));
        assert!(!v.has_entity(101) && v.has_entity(90) && !v.has_entity_name("Rabbit") && v.has_entity_name("Pig"));
        assert!(!v.has_rule("randomTickSpeed") && v.has_rule("doFireTick"));
        assert_eq!(current(), SrvVer::V1_8_9);
        std::thread::spawn(|| {
            set_current(SrvVer::V1_7_10);
            assert_eq!(current(), SrvVer::V1_7_10);
        })
        .join()
        .unwrap();
        assert_eq!(current(), SrvVer::V1_8_9, "다른 스레드와 안 섞임");
    }
}
