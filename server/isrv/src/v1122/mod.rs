//! 1.12.2 서버 (프로토콜 340) — 레인 s1122. 차이 지도: docs/lanes/isrv-v1122.md
//!
//! 방식 (shino 지시): 처음부터 만들지 않는다. isrv 1.8.9 서버가 바탕이고, 정품 서버 1.8.9 ↔ 1.12.2 의 차이만
//! `SrvVer::V1_12_2` 갈래로 둔다.
//! - 와이어: 게임 코드는 1.8.9 패킷을 그대로 만들고, 연결의 쓰기/읽기 스레드가 1.12.2 형식으로 고쳐 쓴다 (`wire`·`chunk`·`meta`·`item`·`sound`).
//!   번호표는 클라 레인(src/ver/v1122, docs/lanes/v1122.md)의 표를 거꾸로 쓴 것.
//! - 게임 규칙(1.9 전투·배고픔·포션 수치 …)은 `combat` 등에서 `SrvVer::V1_12_2` 일 때만.
//! 모드 v5/v6 서버 쪽은 1.8.9 번호·이름을 그대로 본다 (와이어 바깥에서만 바뀜).

pub mod adv_table;
pub mod arrow12;
pub mod advance;
pub mod block_tick;
pub mod blocks;
#[cfg(test)]
mod blocks_tests;
pub mod chunk;
pub mod combat;
pub mod elytra;
pub mod endfight;
pub mod fish12;
pub mod boat;
pub mod bossbar;
pub mod hand;
pub mod item;
pub mod meta;
pub mod names;
pub mod function;
#[cfg(test)]
mod misc12_tests;
#[cfg(test)]
mod fix12s_tests;
pub mod proj;
pub mod cloud;
pub mod dragon12;
pub mod recipe;
pub mod shield;
pub mod spawn12;
pub mod loot12;
pub mod structblock;
pub mod structgen;
pub mod sound;
pub mod tables;
pub mod wire;
