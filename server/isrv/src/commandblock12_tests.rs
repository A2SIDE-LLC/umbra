//! ---- isrv12b ---- 1.12.2 명령 블록 (apo·avm·amj) 시험. `cargo test --release --lib commandblock`

use super::*;
use crate::ver::{set_current, SrvVer};

fn srv12(tag: &str) -> Server {
    set_current(SrvVer::V1_12_2);
    let mut s = crate::randtick::tests::overworld(tag);
    s.props.ver = SrvVer::V1_12_2;
    s.props.command_blocks = true;
    s
}

/// 세계 총 시간도 한 틱씩 (amj.a 가 같은 틱 두 번 실행을 막는다)
fn step(s: &mut Server, n: usize) {
    for _ in 0..n {
        s.tick += 1;
        let t = s.level.time() + 1;
        s.level.set_time(t, t);
        crate::tick::world_tick(s);
    }
}

/// 명령 블록 하나 놓기: state = id<<4 | facing | 조건부 8
fn put(s: &mut Server, x: i32, y: i32, z: i32, id: u16, meta: u16, cmd: &str, auto: bool) {
    crate::tick::set_block(s, x, y, z, (id << 4) | meta);
    let mut c = default_tile12(id, x, y, z);
    c.set("Command", Tag::Str(cmd.into()));
    c.set("auto", Tag::Byte(auto as i8));
    crate::tile::put_nbt(s, x, y, z, c);
}

const EAST: u16 = 5;

#[test]
fn impulse_then_chain_and_conditional() {
    let mut s = srv12("cb12chain");
    put(&mut s, 0, 4, 0, BLOCK, EAST, "setblock ~ ~2 ~ stone", false);
    put(&mut s, 1, 4, 0, CHAIN, EAST, "setblock ~ ~2 ~ gold_block", true);
    put(&mut s, 2, 4, 0, CHAIN, EAST | 8, "setblock ~ ~2 ~ diamond_block", true);
    // 실패하는 명령 → 뒤의 조건부는 안 돈다
    put(&mut s, 3, 4, 0, CHAIN, EAST, "nosuchcommand", true);
    put(&mut s, 4, 4, 0, CHAIN, EAST | 8, "setblock ~ ~2 ~ emerald_block", true);
    step(&mut s, 2);
    assert_eq!(s.world.get(0, 6, 0), 0, "전원 없으면 안 돈다");
    // 레드스톤 블록을 충격 블록 아래에
    crate::tick::set_block(&mut s, 0, 3, 0, 152 << 4);
    step(&mut s, 3);
    assert_eq!(s.world.get(0, 6, 0) >> 4, 1);
    assert_eq!(s.world.get(1, 6, 0) >> 4, 41);
    assert_eq!(s.world.get(2, 6, 0) >> 4, 57, "조건부: 뒤 칸 성공");
    assert_eq!(s.world.get(4, 6, 0), 0, "조건부: 뒤 칸 실패면 안 돎");
    let t = crate::tile::get_nbt(&s, 0, 4, 0).unwrap();
    assert!(t.boolean("powered"));
    assert_eq!(t.int("SuccessCount"), 1);
    assert_eq!(crate::tile::get_nbt(&s, 4, 4, 0).unwrap().int("SuccessCount"), 0);
    // 충격 블록은 한 번만 — 위를 지워도 다시 안 놓는다
    crate::tick::set_block(&mut s, 0, 6, 0, 0);
    step(&mut s, 5);
    assert_eq!(s.world.get(0, 6, 0), 0);
    set_current(SrvVer::V1_8_9);
}

#[test]
fn repeating_always_active_runs_each_tick() {
    let mut s = srv12("cb12rep");
    put(&mut s, 0, 4, 0, REPEATING, 1, "setblock ~ ~2 ~ stone", false);
    // avm.b(auto): 꺼짐→켜짐 이면 틱 예약
    let mut c = crate::tile::get_nbt(&s, 0, 4, 0).unwrap();
    set_auto(&s, 0, 4, 0, &mut c, true);
    crate::tile::put_nbt(&mut s, 0, 4, 0, c);
    step(&mut s, 3);
    assert_eq!(s.world.get(0, 6, 0) >> 4, 1);
    for _ in 0..3 {
        crate::tick::set_block(&mut s, 0, 6, 0, 0);
        step(&mut s, 1);
        assert_eq!(s.world.get(0, 6, 0) >> 4, 1, "반복 블록은 매 틱");
    }
    let t = crate::tile::get_nbt(&s, 0, 4, 0).unwrap();
    assert_eq!(t.int("LastExecution"), s.level.time());
    // 항상 켜짐을 끄면 멈춘다
    let mut c = t.clone();
    c.set("auto", Tag::Byte(0));
    crate::tile::put_nbt(&mut s, 0, 4, 0, c);
    step(&mut s, 2);
    crate::tick::set_block(&mut s, 0, 6, 0, 0);
    step(&mut s, 3);
    assert_eq!(s.world.get(0, 6, 0), 0);
    set_current(SrvVer::V1_8_9);
}

#[test]
fn same_tick_runs_once() {
    let mut s = srv12("cb12once");
    put(&mut s, 0, 4, 0, BLOCK, 1, "say hi", false);
    let mut c = crate::tile::get_nbt(&s, 0, 4, 0).unwrap();
    assert_eq!(trigger(&mut s, 0, 4, 0, &mut c).0, true);
    assert_eq!(trigger(&mut s, 0, 4, 0, &mut c).0, false, "amj.a: R() == LastExecution 이면 거짓");
    c.set("UpdateLastExecution", Tag::Byte(0));
    assert_eq!(trigger(&mut s, 0, 4, 0, &mut c).0, true, "UpdateLastExecution 끄면 같은 틱에도");
    c.set("Command", Tag::Str("Searge".into()));
    trigger(&mut s, 0, 4, 0, &mut c);
    assert!(c.str("LastOutput").contains("#itzlipofutzli"));
    set_current(SrvVer::V1_8_9);
}

#[test]
fn auto_cmd_packet_switches_block() {
    let mut s = srv12("cb12auto");
    let (conn, rx) = crate::conn::Conn::test();
    let mut p = crate::player::Player::new(1, "op".into(), 1, conn);
    p.joined = true;
    p.mode = 1;
    s.players.push(p);
    s.perms.ops.push(crate::perm::OpEntry { uuid: 1, name: "op".into(), level: 4, bypass: false });
    put(&mut s, 0, 4, 0, BLOCK, 3, "", false);
    let mut d = crate::proto::Out(Vec::new());
    d.i32(0).i32(4).i32(0).string("setblock ~ ~2 ~ stone").bool(true).string("b").bool(true).bool(true);
    on_plugin(&mut s, 0, "MC|AutoCmd", &d.0);
    let st = s.world.get(0, 4, 0);
    assert_eq!(st, (REPEATING << 4) | 3 | 8, "반복 + 남쪽 + 조건부");
    let t = crate::tile::get_nbt(&s, 0, 4, 0).unwrap();
    assert!(t.boolean("auto"));
    assert_eq!(t.str("Command"), "setblock ~ ~2 ~ stone");
    drop(rx);
    // 조건부인데 뒤(북쪽 0,4,-1)가 명령 블록이 아니다 → 안 돈다
    step(&mut s, 3);
    assert_eq!(s.world.get(0, 6, 0), 0);
    // 조건부 끄기 → 돈다
    let mut d = crate::proto::Out(Vec::new());
    d.i32(0).i32(4).i32(0).string("setblock ~ ~2 ~ stone").bool(true).string("AUTO").bool(false).bool(true);
    on_plugin(&mut s, 0, "MC|AutoCmd", &d.0);
    step(&mut s, 3);
    assert_eq!(s.world.get(0, 6, 0) >> 4, 1);
    set_current(SrvVer::V1_8_9);
}

#[test]
fn not_enabled_message() {
    let mut s = srv12("cb12off");
    s.props.command_blocks = false;
    let (conn, rx) = crate::conn::Conn::test();
    let mut p = crate::player::Player::new(1, "op".into(), 1, conn);
    p.joined = true;
    p.mode = 1;
    s.players.push(p);
    put(&mut s, 0, 4, 0, BLOCK, 3, "", false);
    on_plugin(&mut s, 0, "MC|AutoCmd", &[0; 4]);
    assert!(rx.try_iter().count() > 0, "advMode.notEnabled 채팅");
    set_current(SrvVer::V1_8_9);
}
