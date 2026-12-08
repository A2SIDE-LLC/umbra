//! ---- onecmd ---- 1.8 원커맨드 묶음이 기대는 것들 (tools/onecmd 의 정품 대조에서 나온 값)
//! uy EntityFallingBlock · pk.a/ak/al 탈것 · vc 명령 블록 수레 · ev 채팅 성분 처리

use crate::nbt::Tag;
use crate::server::Server;

fn srv(tag: &str) -> Server {
    crate::randtick::tests::overworld(tag)
}

/// dim_tick 의 엔티티 부분만 (세계 틱 → 엔티티 → 몹 → 탈것 → 거치대 → 일반 탄 쪽)
fn step(s: &mut Server, n: usize) {
    for _ in 0..n {
        s.tick += 1;
        crate::tick::world_tick(s);
        crate::entity::tick_entities(s);
        crate::mob::tick(s);
        crate::vehicle::tick(s);
        crate::armorstand::tick(s);
        crate::ride::tick(s);
    }
}

fn falling(s: &Server) -> usize {
    s.entities.iter().filter(|e| !e.removed && matches!(e.kind, crate::entity::Kind::Falling { .. })).count()
}

/// 정품 대조(e 묶음): 콘솔 정수 좌표로 태워도 y 4 부터 쌓이고, 명령 블록은 TileEntityData 의 Command 를 받는다.
/// 바깥 태그가 탄 쪽(위) — 가장 안쪽 Riding 이 맨 아래 탈것이다
#[test]
fn falling_chain_stacks_and_merges_tile_data() {
    let mut s = srv("oc-chain");
    crate::cmd::run(
        &mut s,
        None,
        "summon FallingSand 0 5 0 {Block:redstone_block,Time:1,Riding:{id:FallingSand,Block:command_block,Time:1,TileEntityData:{Command:/say 1},Riding:{id:FallingSand,Block:command_block,Time:1,TileEntityData:{Command:/say 2}}}}",
    );
    assert_eq!(falling(&s), 3);
    step(&mut s, 30);
    assert_eq!(falling(&s), 0, "다 놓임");
    assert_eq!(s.world.get(0, 6, 0) >> 4, 152, "맨 위(바깥 태그) 레드스톤 블록");
    for (y, c) in [(5, "/say 1"), (4, "/say 2")] {
        assert_eq!(s.world.get(0, y, 0) >> 4, 137, "y {y} 명령 블록");
        let t = crate::tile::get_nbt(&s, 0, y, 0).expect("명령 블록 타일");
        assert_eq!(t.str("Command"), c);
        // uy: TileEntityData 를 합칠 때 x·y·z 는 놓인 칸 그대로
        assert_eq!((t.int("x"), t.int("y"), t.int("z")), (0, y as i64, 0));
    }
}

/// uy.t_: Time 이 0 에서 1 이 될 때 제 칸이 같은 블록이면 지우고 떨어지고, 아니면 바로 죽는다
#[test]
fn falling_time_zero_rule() {
    let mut s = srv("oc-time0");
    crate::cmd::run(&mut s, None, "summon FallingSand 2 9 2 {Block:sand,Time:0}");
    crate::cmd::run(&mut s, None, "setblock -2 4 -2 sand");
    crate::cmd::run(&mut s, None, "summon FallingSand -2 4 -2 {Block:sand,Time:0}");
    step(&mut s, 20);
    assert_eq!(falling(&s), 0);
    assert_eq!(s.world.get(2, 4, 2), 0, "죽은 쪽은 아무것도 안 놓음");
    assert_eq!(s.world.get(-2, 4, -2) >> 4, 12, "제 칸을 지우고 다시 놓임");
}

/// pk.al: 탄 쪽 y = 탈것 y + 탈것 an()(거치대 = 높이 1.975 × 0.75) + 탄 쪽 am()(0). 저장은 탄 쪽이 뿌리, Riding 에 탈것
#[test]
fn falling_block_rides_armor_stand() {
    let mut s = srv("oc-stand");
    crate::cmd::run(&mut s, None, "summon FallingSand -2 6 2 {Block:stone,Time:1,Riding:{id:ArmorStand,NoGravity:1}}");
    step(&mut s, 5);
    let e = s.entities.iter().find(|e| !e.removed).expect("떨어지는 블록이 남음 (탄 채로는 땅에 안 닿음)");
    let v = crate::ride::riding_of(&s, e.eid).expect("거치대에 탐");
    let (_, vy, _, an) = crate::ride::vehicle_pos(&s, v).unwrap();
    assert!((an - 1.975f32 as f64 * 0.75).abs() < 1e-6);
    assert!((e.y - (vy + an)).abs() < 1e-9, "y {} vs {}", e.y, vy + an);
    let saved = crate::entity::saved(&s);
    assert_eq!(saved.len(), 1);
    let root = &saved[0].1;
    assert_eq!(root.str("id"), "FallingSand");
    assert_eq!(root.compound("Riding").map(|r| r.str("id")), Some("ArmorStand"));
}

/// vc: 명령은 수레 목록이 제자리에 있을 때 돈다 — 자기 자신을 지우는 kill @e[type=MinecartCommandBlock,r=1] 이 먹어야 한다
#[test]
fn command_cart_sees_carts() {
    let mut s = srv("oc-cart");
    crate::cmd::run(&mut s, None, "setblock 0 3 0 redstone_block");
    crate::cmd::run(&mut s, None, "setblock 0 4 0 activator_rail");
    crate::cmd::run(&mut s, None, "summon MinecartCommandBlock 0.5 4 0.5 {Command:kill @e[type=MinecartCommandBlock,r=1]}");
    let n = || crate::vehicle::with(|v| v.carts.iter().filter(|c| !c.removed).count());
    assert_eq!(n(), 1);
    step(&mut s, 10);
    assert_eq!(n(), 0, "수레가 스스로 지워짐");
}

/// ev: score 성분은 지금 점수로 value 를 채우고, 선택자는 이름으로 바뀐다
#[test]
fn tellraw_score_component() {
    let mut s = srv("oc-score");
    crate::cmd::run(&mut s, None, "scoreboard objectives add s dummy");
    crate::cmd::run(&mut s, None, "scoreboard players set Bob s 7");
    let v: serde_json::Value = serde_json::from_str(r#"["a",{"score":{"name":"Bob","objective":"s"}}]"#).unwrap();
    let out = crate::cmd_run::process_component(&s, None, (0.0, 4.0, 0.0), &v, None).unwrap();
    assert_eq!(out["extra"][0]["score"]["value"], "7");
    assert_eq!(out["text"], "a");
    let none: serde_json::Value = serde_json::from_str(r#"{"score":{"name":"Nobody","objective":"s"}}"#).unwrap();
    let out = crate::cmd_run::process_component(&s, None, (0.0, 4.0, 0.0), &none, None).unwrap();
    assert_eq!(out["score"]["value"], "");
}

/// be: setblock 의 dataTag 는 새 타일에 읽혀 들어간다 (예전엔 id 없는 태그로 갈아 끼워 Command 가 빈칸이 됐다)
#[test]
fn setblock_data_tag_reads_into_tile() {
    let mut s = srv("oc-setblock");
    crate::cmd::run(&mut s, None, "setblock 1 4 1 command_block 0 replace {Command:say hi there,TrackOutput:0b}");
    let t = crate::tile::get_nbt(&s, 1, 4, 1).unwrap();
    assert_eq!(t.str("Command"), "say hi there");
    assert_eq!(t.str("id"), "Control");
    assert!(matches!(t.get("TrackOutput"), Some(Tag::Byte(0))));
}

/// 정품 대조(b 묶음): 명령 블록 수레 6대가 떨어진 작동 레일 위에서 아래→위로 돌고, 맨 위 kill 이 모두 지운다.
/// 정품 결과: 수레 0, 기둥(0,4..6,0) 공기, 양털 14 가 (0,9,0), 레드스톤이 (1,4,0) — 오른쪽 아래 정리 명령 블록이 지운 뒤
#[test]
fn command_cart_chain_runs_and_cleans_up() {
    let mut s = srv("oc-cartchain");
    let line = include_str!("../../../tools/onecmd/cases/b_cartchain.txt").lines().find(|l| l.starts_with("setblock 0 4 0")).unwrap();
    crate::cmd::run(&mut s, None, line);
    crate::cmd::run(&mut s, None, "setblock 1 4 0 redstone_block");
    let carts = || crate::vehicle::with(|v| v.carts.iter().filter(|c| !c.removed).map(|c| (c.eid, c.x, c.y, c.z, c.riding)).collect::<Vec<_>>());
    for t in 0..120 {
        step(&mut s, 1);
        if t < 40 && t % 2 == 0 {
            eprintln!("t{t} carts {:?} ents {:?}", carts(), s.entities.iter().filter(|e| !e.removed).map(|e| (e.eid, e.y, e.riding)).collect::<Vec<_>>());
        }
    }
    let col: Vec<u16> = (4..=9).map(|y| s.world.get(0, y, 0)).collect();
    eprintln!("col {:?}", col.iter().map(|v| (v >> 4, v & 15)).collect::<Vec<_>>());
    assert!(carts().is_empty(), "수레 남음 {:?}", carts());
    assert_eq!(s.world.get(0, 9, 0), (35 << 4) | 14);
    for y in 4..=6 {
        assert_eq!(s.world.get(0, y, 0), 0, "y {y}");
    }
}

/// 정품 대조(f 묶음, shino 11-07 "가마솥 안 깔림"): 수레 102대 + 모래 3개 사슬. 예전엔 탄 쪽 갱신을 깊이 64 에서 끊어
/// 위쪽 수레 41대가 소환 자리(돌 속)에 남고, 맨 위 kill 이 안 먹어 사슬이 계속 돌며 blockdata 뒤 fill command_block 이 명령을 지웠다.
/// 정품 adm.a(pk, boolean) 는 l 로 재귀 — 제한 없음. 정품 결과: 수레 0, 처음 기둥(0,4..7,0) 공기, 가운데 줄(3,5..9,0) 레드스톤 블록
#[test]
fn long_cart_chain_grill() {
    let mut s = srv("oc-grill");
    let line = include_str!("../../../tools/onecmd/cases/f_grill.txt").lines().find(|l| l.starts_with("setblock 0 4 0")).unwrap();
    crate::cmd::run(&mut s, None, line);
    crate::cmd::run(&mut s, None, "setblock 1 4 0 redstone_block");
    let carts = || crate::vehicle::with(|v| v.carts.iter().filter(|c| !c.removed).count());
    step(&mut s, 200);
    assert_eq!(carts(), 0, "수레 남음");
    for y in 4..=7 {
        assert_eq!(s.world.get(0, y, 0), 0, "처음 기둥 y {y}");
    }
    for y in 5..=9 {
        assert_eq!(s.world.get(3, y, 0) >> 4, 152, "가운데 줄 y {y}");
    }
    let t = crate::tile::get_nbt(&s, 4, 5, -1).unwrap();
    assert!(t.str("Command").starts_with("scoreboard players set"), "명령이 지워짐: {:?}", t.str("Command"));
}
