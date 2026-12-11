//! ---- iscmd ---- 1.12.2 선택자(bq)·태그(vg.aH)·scoreboard players tag(dg) 시험. 소켓 없는 평지 서버

use super::*;
use crate::mob::Kind;
use crate::server::{test_server, Server};
use crate::ver::{set_current, SrvVer};

struct V12;
impl V12 {
    fn on() -> V12 {
        set_current(SrvVer::V1_12_2);
        V12
    }
}
impl Drop for V12 {
    fn drop(&mut self) {
        set_current(SrvVer::V1_8_9);
    }
}

fn srv12(tag: &str) -> Server {
    let mut s = test_server(tag, 2);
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

fn mob(srv: &mut Server, kind: Kind, x: f64, z: f64) -> usize {
    let eid = crate::mob::summon(srv, kind, x, 4.0, z);
    let i = srv.mobs.list.iter().position(|m| m.eid == eid).unwrap();
    let m = &mut srv.mobs.list[i];
    m.no_ai = true;
    m.place(x, 4.0, z, 0.0, 0.0);
    i
}

fn pick(srv: &Server, me: Option<usize>, s: &str) -> Vec<Target> {
    let sel = crate::cmd_sel::parse(s).unwrap().unwrap();
    crate::cmd_sel::select(srv, me, (0.5, 4.0, 0.5), &sel)
}

fn run(srv: &mut Server, me: Option<usize>, line: &str) -> Vec<String> {
    crate::cmd::run_at_perm(srv, me, None, line, (0.5, 4.0, 0.5))
}

#[test]
fn at_s_and_type_on_r() {
    let _v = V12::on();
    let mut srv = srv12("sel12s");
    let a = add_player(&mut srv, 0.5, 4.0, 0.5);
    let _b = add_player(&mut srv, 3.5, 4.0, 0.5);
    let z = mob(&mut srv, Kind::Zombie, 5.5, 0.5);
    assert_eq!(pick(&srv, Some(a), "@s"), vec![Target::Player(a)]);
    assert!(pick(&srv, None, "@s").is_empty(), "콘솔은 f() 가 없다");
    // @s 거르개: m=1 이 아니면 빈 목록
    assert!(pick(&srv, Some(a), "@s[m=1]").is_empty());
    assert_eq!(pick(&srv, Some(a), "@s[m=survival]"), vec![Target::Player(a)]);
    assert_eq!(pick(&srv, Some(a), "@s[m=!c]"), vec![Target::Player(a)]);
    // @r[type=zombie] 은 몹을 고른다 (1.12 bq.a(map,kind): e·r·s)
    assert_eq!(pick(&srv, None, "@r[type=zombie]"), vec![Target::Mob(z)]);
    assert_eq!(pick(&srv, None, "@e[type=minecraft:zombie]"), vec![Target::Mob(z)]);
    // @p 의 type 은 무시하고 플레이어만
    assert_eq!(pick(&srv, None, "@p[type=zombie]"), vec![Target::Player(a)]);
}

#[test]
fn exact_distance_from_sender_vector() {
    let _v = V12::on();
    let mut srv = srv12("sel12r");
    let a = add_player(&mut srv, 0.5, 4.0, 0.5);
    let b = add_player(&mut srv, 2.4, 4.0, 0.5);
    // 기준점 = 보낸 자리 (0.5,4,0.5) 그대로. b 는 1.9 떨어짐 → r=1 밖, r=2 안
    assert_eq!(pick(&srv, Some(a), "@a[r=1]"), vec![Target::Player(a)]);
    assert_eq!(pick(&srv, Some(a), "@a[r=2]"), vec![Target::Player(a), Target::Player(b)]);
    assert_eq!(pick(&srv, Some(a), "@a[rm=1]"), vec![Target::Player(b)]);
    // x 를 주면 int+0.5: x=2 → 2.5, b 까지 0.1
    assert_eq!(pick(&srv, Some(a), "@a[x=2,y=4,z=0,r=1]"), vec![Target::Player(b)]);
}

#[test]
fn unknown_key_is_error_line() {
    let _v = V12::on();
    let mut srv = srv12("sel12k");
    let a = add_player(&mut srv, 0.5, 4.0, 0.5);
    let out = run(&mut srv, Some(a), "kill @e[foo=1]");
    assert!(out.iter().any(|l| l.contains("commands.generic.selector_argument") && l.contains("foo=1")), "{out:?}");
    // 1.8 이름 없는 값은 1.12 에서 오류
    let out = run(&mut srv, Some(a), "kill @e[0,0,0,5]");
    assert!(out.iter().any(|l| l.contains("selector_argument")), "{out:?}");
}

#[test]
fn rotation_wraps_to_minus_180() {
    let _v = V12::on();
    let mut srv = srv12("sel12rot");
    let a = add_player(&mut srv, 0.5, 4.0, 0.5);
    srv.players[a].yaw = 350.0;
    // rk.b(350) = -10 → ry=0,rym=-20 에 든다
    assert_eq!(pick(&srv, Some(a), "@a[rym=-20,ry=0]"), vec![Target::Player(a)]);
    assert!(pick(&srv, Some(a), "@a[rym=0,ry=20]").is_empty());
}

#[test]
fn scoreboard_players_tag_and_selector() {
    let _v = V12::on();
    let mut srv = srv12("sel12tag");
    let a = add_player(&mut srv, 0.5, 4.0, 0.5);
    let z = mob(&mut srv, Kind::Zombie, 5.5, 0.5);
    let zu = Target::Mob(z).uuid_name(&srv);
    let out = run(&mut srv, Some(a), &format!("scoreboard players tag {zu} add boss"));
    assert!(out.iter().any(|l| l.contains("commands.scoreboard.players.tag.success.add") && l.contains("boss")), "{out:?}");
    let out = run(&mut srv, Some(a), "scoreboard players tag p0 add b");
    assert!(!crate::cmd::failed(&out), "{out:?}");
    run(&mut srv, Some(a), "scoreboard players tag p0 add a");
    assert_eq!(crate::tags::get(&srv, Target::Player(a)), ["a", "b"], "HashSet 순서");
    assert_eq!(pick(&srv, None, "@e[tag=boss]"), vec![Target::Mob(z)]);
    assert_eq!(pick(&srv, None, "@e[tag=!boss,type=zombie]"), vec![]);
    // tag= 빈 값 = 태그 없는 것: 둘 다 태그가 있다
    assert!(pick(&srv, None, "@e[tag=]").is_empty());
    let out = run(&mut srv, Some(a), "scoreboard players tag p0 list");
    assert!(out.iter().any(|l| l.contains("commands.scoreboard.players.tag.list")) && out.iter().any(|l| l.contains("a and b")), "{out:?}");
    let out = run(&mut srv, Some(a), "scoreboard players tag p0 remove zz");
    assert!(out.iter().any(|l| l.contains("commands.scoreboard.players.tag.notFound")), "{out:?}");
    // NBT 조건: 맞지 않으면 tagMismatch
    let out = run(&mut srv, Some(a), "scoreboard players tag p0 add c {XpLevel:99}");
    assert!(out.iter().any(|l| l.contains("tagMismatch")), "{out:?}");
    // 저장 NBT 에 Tags 가 들어간다 (vg.e(fy))
    let nbt = srv.players[a].save_nbt(0);
    assert_eq!(nbt.list("Tags").len(), 2);
    // 1.8 서버에는 tag 하위 명령이 없다
    set_current(SrvVer::V1_8_9);
    srv.props.ver = SrvVer::V1_8_9;
    let out = run(&mut srv, Some(a), "scoreboard players tag p0 add x");
    assert!(out.iter().any(|l| l.contains("commands.scoreboard.players.usage")), "{out:?}");
}

#[test]
fn achievement_gone_on_112() {
    let _v = V12::on();
    let mut srv = srv12("sel12ach");
    let a = add_player(&mut srv, 0.5, 4.0, 0.5);
    let out = run(&mut srv, Some(a), "achievement give *");
    assert!(out.iter().any(|l| l.contains("commands.generic.notFound")), "{out:?}");
}

/// ---- iscmd (fix12s-core 넘김) ---- /effect 24~27 · /xp 막대·레벨 · 1.12 블록 이름 · /enchant 보물(수선)
#[test]
fn fix12s_handoff_commands() {
    let _v = V12::on();
    let mut s = srv12("sel12-fix12s");
    let p = add_player(&mut s, 0.5, 4.0, 0.5);
    let o = run(&mut s, None, "effect p0 24 10");
    assert!(o[0].contains("commands.effect.success"), "{o:?}");
    let o = run(&mut s, None, "effect p0 minecraft:levitation 10");
    assert!(o[0].contains("commands.effect.success"), "{o:?}");
    // 정품 ae → wn.u: 100 점이면 레벨 7 (7+2·0 … 누적 7,9,11,13,15,17,19 = 91, 남은 9/21)
    run(&mut s, None, "xp 100 p0");
    assert_eq!(s.players[p].xp_total, 100);
    assert_eq!(s.players[p].xp_level, 7);
    assert!((s.players[p].xp_bar - 9.0 / 21.0).abs() < 1e-3, "{}", s.players[p].xp_bar);
    run(&mut s, None, "xp 3L p0");
    assert_eq!(s.players[p].xp_level, 10);
    let o = run(&mut s, None, "setblock 0 10 0 white_glazed_terracotta");
    assert!(o[0].contains("commands.setblock.success"), "{o:?}");
    assert_eq!(s.world.get(0, 10, 0) >> 4, 235);
    // 수선(70, 보물)도 명령으로는 붙는다 (cd.java:44 는 alk.a(aip) 만)
    s.players[p].inv.main[0] = Some(crate::proto::Item::new(276, 1, 0));
    s.players[p].inv.held = 0;
    let o = run(&mut s, None, "enchant p0 70");
    assert!(o[0].contains("commands.enchant.success"), "{o:?}");
}

/// ---- iscmd (audit712 #8) ---- 1.7.10: 관전자 없음
#[test]
fn gamemode_spectator_refused_on_17() {
    crate::ver::set_current(SrvVer::V1_7_10);
    let mut s = test_server("sel12-gm17", 2);
    s.props.ver = SrvVer::V1_7_10;
    add_player(&mut s, 0.5, 4.0, 0.5);
    let o = run(&mut s, None, "gamemode 3 p0");
    assert!(o[0].contains("commands.generic.num.tooBig"), "{o:?}");
    let o = run(&mut s, None, "gamemode sp p0");
    assert!(o[0].contains("commands.generic.num.invalid"), "{o:?}");
    let o = run(&mut s, None, "gamemode 2 p0");
    assert!(!crate::cmd::failed(&o), "{o:?}");
    crate::ver::set_current(SrvVer::V1_8_9);
}
