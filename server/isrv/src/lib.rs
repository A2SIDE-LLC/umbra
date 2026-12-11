//! 月蝕 싱글 내장서버 (rsingle). 자바 없이 1.8.9(프로토콜 47) 싱글 세계를 같은 프로세스 스레드로 돌린다.
//! 구조·정품과 다른 점은 docs/lanes/rsingle.md.

pub mod ver; // ---- 버전 사슬 ---- 서버 버전 (1.7.10 · 1.8.9 · 1.12.2)
pub mod v1122; // ---- s1122 ---- 1.12.2 서버 (docs/lanes/isrv-v1122.md)
pub mod v1165; // ---- s1165 ---- 1.16.5 서버 (docs/lanes/isrv-v1165.md)
pub mod datapack; // ---- isdpack ---- 1.13+ 데이터팩 (docs/lanes/isdpack.md)
pub mod flat; // ---- isflat ---- 1.16.5 서버 속 1.13+ 블록·아이템 (docs/lanes/isflat.md)
/// ---- rtmpack ---- 모드 팩 폴더 읽기 (예전 클라 src/mods/pack.rs — 클라·서버 공용)
#[cfg(feature = "mods")]
pub mod modpack;
pub mod armorstand;
pub mod attr_sync;
pub mod beacon;
pub mod block;
pub mod block_names;
pub mod boat;
pub mod bow;
pub mod brewing;
pub mod chunk;
pub mod cmd;
pub mod cmd_build;
pub mod cmd_item;
pub mod cmd_perm;
pub mod cmd_full;
pub mod cmd_run;
pub mod achievement;
pub mod stats;
pub mod cmd_sel;
pub mod cmd_sel12; // ---- iscmd ---- 1.12.2 bq 선택자
pub mod cmd13; // ---- iscmd ---- 1.13+ brigadier 명령 (1.16.5 문법)
pub mod tags; // ---- iscmd ---- 엔티티 태그 (1.9+ Tags)
pub mod cmd_tr;
pub mod combat;
pub mod combat_track;
pub mod commandblock;
pub mod conn;
pub mod container;
pub mod craft;
pub mod crypt;
pub mod dig;
pub mod death_msg;
pub mod dim;
pub mod dimgen;
pub mod drops;
pub mod enchant;
pub mod end;
pub mod entity;
pub mod firework;
pub mod fireball;
pub mod fasthash;
pub mod fishing;
pub mod food_fx;
pub mod furnace;
pub mod gen;
pub mod gson;
pub mod gen_vanilla;
/// ---- wg1165 ---- 1.16.5 세계 생성 어댑터
pub mod gen116;
pub mod jar1165;
pub mod hopper;
pub mod inventory;
pub mod items;
pub mod jrand;
pub mod level;
pub mod lightning;
pub mod minecart;
pub mod mob;
pub mod nbt;
pub mod online;
pub mod par;
pub mod place;
pub mod perm;
#[cfg(feature = "mods")]
pub mod plugin; // ---- isplug ---- 서버 플러그인 (docs/lanes/isplug.md)
pub mod player;
pub mod player_phys;
pub mod portal;
pub mod potion;
pub mod potion_entity;
pub mod prof;
pub mod props;
pub mod proto;
pub mod redstone;
pub mod ride;
#[cfg(test)]
mod onecmd_tests;
#[cfg(test)]
mod sec_tests;
#[cfg(test)]
mod item_fire_tests;
pub mod redstone_diode;
pub mod redstone_power;
pub mod redstone_sensor;
#[cfg(test)]
mod tripwire_tests;
#[cfg(test)]
mod biome_fill_tests;
#[cfg(test)]
mod liquid_tests;
pub mod piston;
pub mod dispenser;
pub mod tnt;
pub mod noteblock;
pub mod region;
pub mod scoreboard;
pub mod server;
pub mod snbt;
pub mod spawn_prep;
pub mod spawn_egg;
pub mod tick;
pub mod tileticks;
pub mod tile;
pub mod track;
pub mod ptrack;
pub mod fileio; // ---- isrvscale ---- 플레이어 파일 쓰기 스레드 // ---- isrvscale ---- 플레이어 트래커 (la/lh)
pub mod trade;
pub mod usercache;
pub mod vehicle;
pub mod siege;
pub mod village;
/// mods v5: 같은 wasm 모드를 클라·서버 양쪽에서 (docs/lanes/mods-v5.md)
pub mod v5;
// ---- mods v6 정책 ---- 기능 그룹·접속 정책·모드별 틱 예산 (docs/lanes/mods-v6.md)
pub mod v6;
// ---- 버전 사슬 s1710 ---- 1.7.10 서버 와이어 번역 (docs/lanes/isrv-versions.md)
pub mod v1710;
// ---- mods v7 몸 ---- 위치 직접·물리 끄기·타기·충돌·예산 저금·모드 소리 (docs/lanes/mods-v7.md)
pub mod v7;
/// ---- animlib ---- 엔진 애니메이션 라이브러리 공용 부분·서버 재생 (docs/lanes/animlib.md)
pub mod animlib;
pub mod weather;
pub mod randtick;
pub mod reach;
#[cfg(test)]
mod combat_tests;
#[cfg(test)]
mod p01_189_tests;
pub mod fire;
pub mod hanging;
pub mod lead;
pub mod map;
pub mod sapling;
pub mod player_env;
pub mod bonemeal;
pub mod sleep;
pub mod clickable;
pub mod world;
pub mod worldborder;
pub mod xp;

pub use server::{start, GenFactory, Handle, NewWorld, Options};

/// 시험·임시 파일 자리: 저장소 .scratch/isrv (gitignore). /tmp(tmpfs) 를 쓰지 않는다
#[doc(hidden)]
pub fn scratch() -> std::path::PathBuf {
    // ISRV_SCRATCH 가 있으면 그 아래 (루트 디스크가 모자랄 때 큰 디스크로 돌리려고)
    let d = match std::env::var_os("ISRV_SCRATCH") {
        Some(p) => std::path::PathBuf::from(p),
        None => std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.scratch/isrv"),
    };
    let _ = std::fs::create_dir_all(&d);
    d
}

#[path = "../../../mods-sdk/src/p4/wire.rs"]
pub mod p4_wire;
#[cfg(feature = "mods")]
pub mod p4_runtime;
