//! 1.16.5 서버 (프로토콜 754) — 레인 s1165. 차이 지도: docs/lanes/isrv-v1165.md
//!
//! 버전 사슬 (docs/lanes/isrv-versions.md): 1.16.5 는 **1.12.2 갈래 위에** 차이만 더한다.
//! - 와이어: 1.8.9 본문 → `v1122::wire::S2c` → 1.12.2 본문 → `v1165::wire::S2c` → 1.16.5. 받기는 거꾸로 (`C2s` 가 1.12 본문을 만들어 v1122 C2s 에 넘김).
//!   1.12 를 거치면 손해인 것(청크·블록 바꿈 — 평탄화 번호, 로그인 성공·JoinGame·Respawn — 형식이 통째로 바뀜)만 1.8 본문에서 바로 만든다.
//! - 표: 클라 레인 v1165 의 data 파일(blocks1165·items1165·sounds1165·particles1165)을 거꾸로 + 이 레인이 정품에서 받은
//!   blocks1165down.json(옛 번호 → 1.16 상태)·codec1165.nbt(Login 레지스트리)·tags1165.bin(태그 패킷 본문).
//! - 게임 규칙: 1.12.2 것 그대로 (`SrvVer::v19()` — 1.9 전투·보조손·1.12 블록/아이템 표). 1.13+ 새 블록·아이템·몹은 서버 속(1.8.9 본문)에 없다 (미확인/다음).
//! 모드 v5/v6 는 늘 1.8.9 번호·이름 (와이어 바깥에서만 바뀜).

pub mod chat;
pub mod chunk;
pub mod item;
pub mod meta;
pub mod rbook; // ---- sp1165b ---- 조합법 책 (서버 쪽)
pub mod stats;
pub mod tables;
pub mod v5map; // ---- content1165 ---- 모드 v5 블록·아이템 번호 (정품 번호 끝 뒤)
pub mod wire;
