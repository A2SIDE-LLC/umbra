//! ---- iscmd ---- 1.16.5 brigadier 명령 시험. 1.13 이상 SrvVer 가 아직 없어 `force` 로 길을 켜고, 효과 몸통은 1.12.2 표로 돈다.
//! 기대 문구는 정품 1.16.5 서버(tools/iscmd/e2e.sh PROTO=754) 와 en_us.json 키에서.

use crate::server::{test_server, Server};
use crate::ver::{set_current, SrvVer};
use serde_json::Value;

struct On;
impl On {
    fn new() -> On {
        set_current(SrvVer::V1_12_2);
        FORCE_GUARD.with(|c| c.set(true));
        On
    }
}
impl Drop for On {
    fn drop(&mut self) {
        set_current(SrvVer::V1_8_9);
        FORCE_GUARD.with(|c| c.set(false));
    }
}
thread_local! { static FORCE_GUARD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }

fn srv(tag: &str) -> Server {
    let mut s = test_server(tag, 0);
    s.props.ver = SrvVer::V1_12_2;
    s
}

fn add_player(srv: &mut Server, x: f64, y: f64, z: f64) -> usize {
    let (conn, rx) = crate::conn::Conn::test();
    std::mem::forget(rx);
    let eid = 1000 + srv.players.len() as i32;
    let mut p = crate::player::Player::new(eid, format!("p{}", srv.players.len()), eid as u128, conn);
    p.joined = true;
    p.x = x;
    p.y = y;
    p.z = z;
    p.on_ground = true;
    srv.players.push(p);
    srv.players.len() - 1
}

/// 콘솔 (권한 4) 로 — 결과 줄들의 JSON
fn run(s: &mut Server, line: &str) -> Vec<Value> {
    let out = super::force(|| crate::cmd::run_at(s, None, line, (0.5, 5.0, 0.5)));
    out.iter().map(|l| serde_json::from_str(&crate::cmd_tr::component(l)).unwrap_or(Value::String(l.clone()))).collect()
}

fn key(v: &Value) -> String {
    if let Some(k) = v["translate"].as_str() {
        return k.to_string();
    }
    v["extra"][0]["translate"].as_str().unwrap_or("").to_string()
}

#[test]
fn unknown_option_has_context_line() {
    let _g = On::new();
    let mut s = srv("c13-ctx");
    let o = run(&mut s, "kill @e[foo=1]");
    assert_eq!(key(&o[0]), "argument.entity.options.unknown");
    assert_eq!(o[0]["color"], "red");
    // 둘째 줄: "kill @e[" + 빨강 밑줄 나머지 + <--[HERE]
    let c = &o[1]["extra"][0];
    assert_eq!(c["color"], "gray");
    assert_eq!(c["extra"][0]["text"], "kill @e[");
    assert_eq!(c["extra"][1]["text"], "foo=1]");
    assert_eq!(c["extra"][2]["translate"], "command.context.here");
}

#[test]
fn long_prefix_gets_ellipsis() {
    let _g = On::new();
    let mut s = srv("c13-ell");
    let o = run(&mut s, "gamerule doFireTick maybe");
    assert_eq!(key(&o[0]), "parsing.bool.invalid");
    let c = &o[1]["extra"][0]["extra"];
    assert_eq!(c[0]["text"], "...");
    assert_eq!(c[1]["text"], "oFireTick ");
}

#[test]
fn gamerule_query_and_set() {
    let _g = On::new();
    let mut s = srv("c13-rule");
    let o = run(&mut s, "gamerule randomTickSpeed");
    assert_eq!(o[0]["translate"], "commands.gamerule.query");
    assert_eq!(o[0]["with"][1], "3");
    let o = run(&mut s, "gamerule keepInventory true");
    assert_eq!(o[0]["translate"], "commands.gamerule.set");
    assert_eq!(s.level.rule("keepInventory"), "true");
    // 1.16 에만 있는 규칙도 기본값으로 답한다
    let o = run(&mut s, "gamerule doInsomnia");
    assert_eq!(o[0]["with"][1], "true");
}

#[test]
fn summon_kill_and_tags() {
    let _g = On::new();
    let mut s = srv("c13-kill");
    let o = run(&mut s, "summon minecraft:pig 3 5 3");
    assert_eq!(o[0]["translate"], "commands.summon.success");
    assert_eq!(o[0]["with"][0]["translate"], "entity.minecraft.pig");
    let o = run(&mut s, "tag @e[type=pig] add hello");
    assert_eq!(o[0]["translate"], "commands.tag.add.success.single");
    let o = run(&mut s, "tag @e[type=pig] add hello");
    assert_eq!(key(&o[0]), "commands.tag.add.failed");
    let o = run(&mut s, "tag @e[type=pig] list");
    assert_eq!(o[0]["translate"], "commands.tag.list.single.success");
    assert_eq!(o[0]["with"][2]["text"], "hello");
    let o = run(&mut s, "execute if entity @e[tag=hello]");
    assert_eq!(o[0]["translate"], "commands.execute.conditional.pass_count");
    assert_eq!(o[0]["with"][0], "1");
    let o = run(&mut s, "kill @e[type=minecraft:pig]");
    assert_eq!(o[0]["translate"], "commands.kill.success.single");
    let o = run(&mut s, "kill @e[type=pig]");
    assert_eq!(key(&o[0]), "argument.entity.notfound.entity");
    let o = run(&mut s, "execute unless entity @e[type=pig]");
    assert_eq!(o[0]["translate"], "commands.execute.conditional.pass");
}

#[test]
fn execute_store_score() {
    let _g = On::new();
    let mut s = srv("c13-store");
    crate::cmd::run_at(&mut s, None, "scoreboard objectives add n dummy", (0.0, 5.0, 0.0));
    run(&mut s, "summon minecraft:cow 1 5 1");
    run(&mut s, "summon minecraft:cow 2 5 2");
    let o = run(&mut s, "execute store result score fake n if entity @e[type=cow]");
    assert_eq!(o[0]["translate"], "commands.execute.conditional.pass_count");
    assert_eq!(s.scoreboard.score("fake", "n").map(|x| x.value), Some(2));
    let o = run(&mut s, "execute if score fake n matches 2..");
    assert_eq!(o[0]["translate"], "commands.execute.conditional.pass");
    let o = run(&mut s, "execute if score fake n matches ..1");
    assert_eq!(key(&o[0]), "commands.execute.conditional.fail");
    // as @e: 갈래마다 실행 — 성공한 갈래 수가 결과
    run(&mut s, "execute store success score fake2 n as @e[type=cow] run tag @s add c");
    assert_eq!(s.scoreboard.score("fake2", "n").map(|x| x.value), Some(1));
    let o = run(&mut s, "tag @e[tag=c] list");
    assert_eq!(o[0]["translate"], "commands.tag.list.multiple.success");
}

#[test]
fn setblock_and_if_block() {
    let _g = On::new();
    let mut s = srv("c13-block");
    let o = run(&mut s, "setblock 1 10 1 minecraft:oak_log[axis=x]");
    assert_eq!(o[0]["translate"], "commands.setblock.success", "{o:?}");
    assert_eq!(s.world.get(1, 10, 1), (17 << 4) | 4);
    let o = run(&mut s, "execute if block 1 10 1 minecraft:oak_log[axis=x]");
    assert_eq!(o[0]["translate"], "commands.execute.conditional.pass");
    let o = run(&mut s, "execute if block 1 10 1 minecraft:oak_log[axis=y]");
    assert_eq!(key(&o[0]), "commands.execute.conditional.fail");
    let o = run(&mut s, "execute if block 1 10 1 minecraft:oak_log");
    assert_eq!(o[0]["translate"], "commands.execute.conditional.pass");
    let o = run(&mut s, "setblock 1 10 1 minecraft:oak_log[axis=x]");
    assert_eq!(key(&o[0]), "commands.setblock.failed");
    let o = run(&mut s, "setblock 1 10 1 minecraft:oak_log[axis=q]");
    assert_eq!(key(&o[0]), "argument.block.property.invalid");
    let o = run(&mut s, "setblock 1 10 1 minecraft:nope");
    assert_eq!(key(&o[0]), "argument.block.id.invalid");
    let o = run(&mut s, "fill 0 20 0 2 20 2 minecraft:stone");
    assert_eq!(o[0]["translate"], "commands.fill.success");
    assert_eq!(o[0]["with"][0], "9");
}

#[test]
fn data_block_merge_get_remove() {
    let _g = On::new();
    let mut s = srv("c13-data");
    run(&mut s, "setblock 0 10 0 minecraft:chest");
    let o = run(&mut s, "data merge block 0 10 0 {CustomName:'\"Box\"'}");
    assert_eq!(o[0]["translate"], "commands.data.block.modified", "{o:?}");
    // 같은 값이면 merge.failed (CustomName 은 정품이 성분 JSON 을 고쳐 적어 두 번째도 modified — 미확인, 그래서 Lock 으로)
    run(&mut s, "data merge block 0 10 0 {Lock:\"k\"}");
    let o = run(&mut s, "data merge block 0 10 0 {Lock:\"k\"}");
    assert_eq!(key(&o[0]), "commands.data.merge.failed");
    let o = run(&mut s, "data get block 0 10 0 x");
    assert_eq!(o[0]["translate"], "commands.data.block.query");
    let o = run(&mut s, "data get block 0 10 0 y 2.5");
    assert_eq!(o[0]["translate"], "commands.data.block.get");
    assert_eq!(o[0]["with"][4], "2.50");
    assert_eq!(o[0]["with"][5], "25");
    let o = run(&mut s, "data remove block 0 10 0 CustomName");
    assert_eq!(o[0]["translate"], "commands.data.block.modified");
    let o = run(&mut s, "data get block 0 10 0 CustomName");
    assert_eq!(key(&o[0]), "arguments.nbtpath.nothing_found");
    let o = run(&mut s, "data get block 5 10 5");
    assert_eq!(key(&o[0]), "commands.data.block.invalid");
    // 안 읽힌 청크 (정품 대조: argument.pos.unloaded)
    let o = run(&mut s, "data get block 9000 10 9000");
    assert_eq!(key(&o[0]), "argument.pos.unloaded");
    let o = run(&mut s, "setblock 9000 10 9000 minecraft:stone");
    assert_eq!(key(&o[0]), "argument.pos.unloaded");
}

#[test]
fn player_feedback_and_permissions() {
    let _g = On::new();
    let mut s = srv("c13-perm");
    let p = add_player(&mut s, 0.5, 5.0, 0.5);
    // op 아님: 권한 2 명령은 나무에서 안 보인다 → 모르는 명령
    let out = super::force(|| crate::cmd::run(&mut s, Some(p), "kill @s"));
    let v: Value = serde_json::from_str(&crate::cmd_tr::component(&out[0])).unwrap();
    assert_eq!(key(&v), "command.unknown.command");
    // 입력에 '/' 가 붙어 문맥 줄이 "/" 로 시작
    let v: Value = serde_json::from_str(&crate::cmd_tr::component(&out[1])).unwrap();
    assert_eq!(v["extra"][0]["extra"][0]["text"], "/");
}

#[test]
fn teleport_location() {
    let _g = On::new();
    let mut s = srv("c13-tp");
    let p = add_player(&mut s, 0.5, 5.0, 0.5);
    let o = run(&mut s, "tp p0 10 6 10");
    assert_eq!(o[0]["translate"], "commands.teleport.success.location.single");
    assert_eq!(o[0]["with"][1], "10.5");
    assert_eq!(s.players[p].x, 10.5);
    let o = run(&mut s, "tp p0 ~ ~1 ~");
    assert_eq!(o[0]["with"][2], "6.0");
    // ---- ely165 ---- 장면 ely.sc 꼴: 선택자 + 상대 x·z + 절대 y + 회전
    let o = run(&mut s, "tp @p ~ 200 ~ 0 0");
    assert_eq!(o[0]["translate"], "commands.teleport.success.location.single", "{o:?}");
    assert_eq!((s.players[p].x, s.players[p].y, s.players[p].z), (0.5, 200.0, 0.5), "콘솔 출처 (0.5, 5, 0.5) 기준 상대");
}

#[test]
fn local_coords_face_south_at_zero_yaw() {
    let _g = On::new();
    let src = super::Src { me: None, ent: None, pos: (0.0, 0.0, 0.0), rot: (0.0, 0.0), perm: 4, eyes: false, silent: false, stores: vec![], dim: None };
    let c = super::args::Coords::Local([0.0, 0.0, 1.0]);
    let (x, y, z) = c.pos(&src);
    assert!(x.abs() < 1e-6 && y.abs() < 1e-6 && (z - 1.0).abs() < 1e-6, "{x} {y} {z}");
}

/// 정품 1.16.5 서버 대조 (tools/iscmd/cases/c16.txt): effect 문구 셋째 인자 = 초, give 아이템 성분, say 선택자 성분
#[test]
fn effect_give_say_shapes() {
    let _g = On::new();
    let mut s = srv("c13-fx");
    add_player(&mut s, 0.5, 5.0, 0.5);
    let o = run(&mut s, "effect give p0 minecraft:speed 10 1");
    assert_eq!(o[0]["translate"], "commands.effect.give.success.single", "{o:?}");
    assert_eq!(o[0]["with"][0]["translate"], "effect.minecraft.speed");
    assert_eq!(o[0]["with"][1]["text"], "p0");
    assert_eq!(o[0]["with"][2], "10");
    let o = run(&mut s, "effect clear p0");
    assert_eq!(o[0]["translate"], "commands.effect.clear.everything.success.single");
    let o = run(&mut s, "effect clear p0");
    assert_eq!(key(&o[0]), "commands.effect.clear.everything.failed");
    let o = run(&mut s, "give p0 minecraft:diamond 3");
    let ic = &o[0]["with"][1];
    assert_eq!(ic["translate"], "chat.square_brackets", "{o:?}");
    assert_eq!(ic["with"][0]["extra"][0]["translate"], "item.minecraft.diamond");
    assert_eq!(ic["hoverEvent"]["contents"]["count"], 3);
    let o = run(&mut s, "time set 18000");
    assert_eq!(o[0]["with"][0], "18000");
    let o = run(&mut s, "weather rain");
    assert_eq!(o[0]["translate"], "commands.weather.set.rain");
}

/// s1165 합친 뒤: 1.16.5 서버면 force 없이 brigadier 길 (나무에 있는 명령), 없는 명령은 옛 1.12 몸통
#[test]
fn v1165_server_uses_brigadier_without_force() {
    set_current(SrvVer::V1_16_5);
    let mut s = test_server("c13-v16", 0);
    s.props.ver = SrvVer::V1_16_5;
    let o: Vec<Value> = crate::cmd::run_at(&mut s, None, "kill @e[foo=1]", (0.5, 5.0, 0.5)).iter().map(|l| serde_json::from_str(&crate::cmd_tr::component(l)).unwrap()).collect();
    assert_eq!(key(&o[0]), "argument.entity.options.unknown");
    // achievement 은 1.16 에도 없다 (옛 길 — commands.generic.notFound)
    let o = crate::cmd::run_at(&mut s, None, "achievement give x", (0.5, 5.0, 0.5));
    assert!(o[0].contains("commands.generic.notFound"), "{o:?}");
    // ---- iscmd2 ---- scoreboard 는 이제 나무에 있다 (c16s yc) — 1.16.5 에 players tag 는 없으므로 정품처럼 command.unknown.argument
    let o = crate::cmd::run_at(&mut s, None, "scoreboard players tag", (0.5, 5.0, 0.5));
    assert!(o[0].contains("command.unknown.argument"), "{o:?}");
    set_current(SrvVer::V1_8_9);
}

/// ---- bug1165 ---- 1.16 /summon 던지는 것 4종·tnt (예전엔 summon.failed). tnt 는 Fuse 없으면 0 → 다음 틱에 터짐 (정품 bcw.readAdditionalSaveData)
#[test]
fn summon16_throwables_and_tnt() {
    let _g = On::new();
    let mut s = srv("c13-throw");
    let before = crate::bow::snowball::count();
    for n in ["snowball", "egg", "ender_pearl", "experience_bottle"] {
        let o = run(&mut s, &format!("summon minecraft:{n} 3 6 3"));
        assert_eq!(o[0]["translate"], "commands.summon.success", "{n}: {o:?}");
    }
    assert_eq!(crate::bow::snowball::count(), before + 4);
    let t0 = crate::tnt::count();
    let o = run(&mut s, "summon minecraft:tnt 3 6 3");
    assert_eq!(o[0]["translate"], "commands.summon.success", "{o:?}");
    assert_eq!(crate::tnt::count(), t0 + 1);
    crate::tnt::tick(&mut s);
    assert_eq!(crate::tnt::count(), t0, "Fuse 0 → 바로 터짐");
    let o = run(&mut s, "summon minecraft:tnt 3 6 3 {Fuse:40s}");
    assert_eq!(o[0]["translate"], "commands.summon.success", "{o:?}");
    crate::tnt::tick(&mut s);
    assert_eq!(crate::tnt::count(), t0 + 1, "Fuse 40 은 남음");
}

/// LAN 공개로 치트를 켜면 (1.16.5 IntegratedServer.publishServer) 이미 들어와 있는 주인에게 권한 사건 + op 명령 나무를 다시 보낸다.
/// 전에는 들어올 때 받은 op 아닌 나무(12개)를 계속 써서 /gamemode 가 클라에서 「알 수 없는 명령」 (shino 제보 11-30)
#[test]
fn lan_cheats_resend_op_tree() {
    set_current(SrvVer::V1_16_5);
    struct Back;
    impl Drop for Back {
        fn drop(&mut self) {
            set_current(SrvVer::V1_8_9);
        }
    }
    let _b = Back;
    let mut s = test_server("c13-lan", 0);
    let (conn, rx) = crate::conn::Conn::test();
    let mut p = crate::player::Player::new(1000, "host".into(), 1000, conn);
    p.joined = true;
    s.players.push(p);
    assert!(!s.is_op(0), "치트 없는 세계 — 처음엔 op 아님");
    assert_eq!(crate::cmd_perm::op_level(&s, 0), -1);
    s.test_lan(Some((0, true)), None);
    assert!(s.is_op(0), "LAN 치트 허용 → 명령 허용");
    assert_eq!(crate::cmd_perm::op_level(&s, 0), 4);
    while rx.try_recv().is_ok() {}
    s.resend_perms_all();
    let n = rx.try_iter().count();
    assert_eq!(n, 2, "권한 사건(24+4) + 명령 나무 두 개");
    // op 나무에는 gamemode 가 있다 (op 아닌 나무에는 없다)
    assert!(super::declare::packet(4).windows(8).any(|w| w == b"gamemode"));
    assert!(!super::declare::packet(0).windows(8).any(|w| w == b"gamemode"));
}

/// ---- rest165 ---- ze execute in <차원>: 출처 세계만 바꾼다 — setblock 은 그 차원 세계에, tp 는 차원을 건너 옮긴다 (ely165 대본 B N1)
#[test]
fn execute_in_nether_sets_and_moves() {
    let _g = On::new();
    let mut s = srv("c13-in");
    let dir = crate::scratch().join(format!("c13-in-{}", std::process::id()));
    crate::dim::open_others(&mut s, &dir, 0);
    let here = s.world.dim;
    s.dims.parked.retain(|x| x.world.dim != here);
    assert!(crate::dim::has_dim(&s, -1));
    let p = add_player(&mut s, 0.5, 5.0, 0.5);
    // 정품도 출처 세계의 청크가 안 읽혔으면 argument.pos.unloaded — 네더 (0, 0) 청크를 읽힌다
    crate::dim::with_dim(&mut s, -1, |s| {
        s.world.load_chunk(0, 0);
    });
    let before = s.world.get(1, 99, 1);
    let o = run(&mut s, "execute in minecraft:the_nether run setblock 1 99 1 minecraft:stone");
    assert_eq!(key(&o[0]), "commands.setblock.success", "{o:?}");
    assert_eq!(s.world.get(1, 99, 1), before, "끼워진 세계는 그대로");
    let nether = crate::dim::with_dim(&mut s, -1, |s| s.world.get(1, 99, 1));
    assert_eq!(nether >> 4, 1, "네더 세계에 돌");
    let o = run(&mut s, "execute in minecraft:the_nether run tp p0 0.5 99 0.5 0 0");
    assert_eq!(key(&o[0]), "commands.teleport.success.location.single", "{o:?}");
    let m: Vec<_> = s.dims.moves.iter().map(|m| (m.uuid, m.to)).collect();
    assert_eq!(m, vec![(s.players[p].uuid, -1)], "네더로 옮기기가 쌓여야");
    let o = run(&mut s, "execute in minecraft:nowhere run say hi");
    assert_eq!(key(&o[0]), "argument.dimension.invalid", "{o:?}");
}
