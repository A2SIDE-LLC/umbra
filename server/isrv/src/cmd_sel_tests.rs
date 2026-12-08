//! 선택자 시험 — 정품 o.java (PlayerSelector) 와 j.java (CommandHandler 펼치기) 대조. 소켓 없는 평지 서버.

use super::*;
use crate::server::{test_server, Server};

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

fn sel(s: &str) -> Sel {
    parse(s).unwrap().unwrap()
}

/// 원점 (0.5, 4, 0.5) 에서 고른 결과
fn pick(srv: &Server, me: Option<usize>, s: &str) -> Vec<Target> {
    select(srv, me, (0.5, 4.0, 0.5), &sel(s))
}

// ── o.c(String): 인자 읽기 ──

#[test]
fn positional_args_are_x_y_z_r() {
    let s = sel("@e[1,2,3,4,type=Pig]");
    assert_eq!(s.get("x"), Some("1"));
    assert_eq!(s.get("y"), Some("2"));
    assert_eq!(s.get("z"), Some("3"));
    assert_eq!(s.get("r"), Some("4"));
    assert_eq!(s.get("type"), Some("Pig"));
    // 빈 자리는 넣지 않는다, 5번째부터는 버린다
    let s = sel("@p[,5,,,9]");
    assert_eq!((s.get("x"), s.get("y"), s.get("z"), s.get("r")), (None, Some("5"), None, None));
    // 이름 붙은 것만
    let s = sel("@a[r=10,rm=2,m=1,name=!pig,score_k_min=3]");
    assert_eq!(s.int("r", -1), 10);
    assert_eq!(s.int("rm", -1), 2);
    assert_eq!(s.get("name"), Some("!pig"));
    assert_eq!(s.get("score_k_min"), Some("3"));
}

#[test]
fn unknown_keys_ignored_and_bad_numbers_fall_back() {
    // 정품에는 "잘못된 인자" 오류가 없다 — 모르는 키는 표에 들어갈 뿐 쓰이지 않는다
    let s = sel("@e[foo=bar,r=abc,c=-]");
    assert_eq!(s.get("foo"), Some("bar"));
    // ns.a(값, 기본): 숫자가 아니면 기본값
    assert_eq!(s.int("r", -1), -1);
    assert_eq!(s.int("c", 0), 0);
    // m=c 는 1.8.9 에서 숫자가 아니라 -1 (거르지 않음)
    assert_eq!(sel("@a[m=c]").int("m", -1), -1);
}

#[test]
fn regex_shape() {
    assert!(is_selector("@p"));
    assert!(is_selector("@e[]"));
    assert!(is_selector("@e[type=!Pig,r=5]"));
    assert!(!is_selector("@s"));
    assert!(!is_selector("@e[type=Pig"));
    assert!(!is_selector("@e[a.b=1]"));
    assert!(!is_selector("@px"));
    assert!(parse("shino").unwrap().is_none());
    // 정규식은 맞지만 이름=값 사슬이 끊기면 거기서 멈춘다
    let s = sel("@e[type=Pig,=x,r=3]");
    assert_eq!(s.get("type"), Some("Pig"));
    assert_eq!(s.get("r"), None);
}

#[test]
fn multi_matches_vanilla_o_a() {
    // c 기본값: @p @r 1, @a @e 0 — 1 이 아니면 여러 대상
    assert!(!multi("@p"));
    assert!(!multi("@r"));
    assert!(multi("@a"));
    assert!(multi("@e"));
    assert!(multi("@e[type=Pig]"));
    assert!(!multi("@e[c=1]"));
    assert!(multi("@p[c=2]"));
    assert!(multi("@p[c=-1]") == true);
    assert!(multi("@a[c=x]"));
    assert!(!multi("shino"));
}

#[test]
fn username_index_table() {
    assert_eq!(expand_index("kill", &["@e[type=Pig]"]), Some(0));
    assert_eq!(expand_index("kill", &["@p"]), None);
    assert_eq!(expand_index("gamemode", &["1", "@a"]), Some(1));
    assert_eq!(expand_index("gamemode", &["@a"]), None);
    assert_eq!(expand_index("achievement", &["give", "x", "@a"]), Some(2));
    assert_eq!(expand_index("replaceitem", &["entity", "@e", "slot.weapon", "1"]), Some(1));
    assert_eq!(expand_index("replaceitem", &["block", "@e"]), None);
    assert_eq!(expand_index("scoreboard", &["players", "set", "@e", "k", "1"]), Some(2));
    assert_eq!(expand_index("scoreboard", &["players", "operation", "a", "k", "+=", "@e", "k"]), Some(5));
    // bc.b: teams 는 2번 자리 (teams join <팀> <이름들> 이면 팀 이름 자리라 펼치지 않는다)
    assert_eq!(expand_index("scoreboard", &["teams", "join", "red", "@a"]), None);
    assert_eq!(expand_index("scoreboard", &["teams", "leave", "@a"]), Some(2));
    assert_eq!(expand_index("say", &["@a"]), None);
    assert_eq!(expand_index("tell", &["@a", "hi"]), Some(0));
    assert_eq!(expand_index("msg", &["@a", "hi"]), Some(0));
}

#[test]
fn uuid_from_string() {
    let u = 0x0123_4567_89ab_cdef_0011_2233_4455_6677u128;
    assert_eq!(uuid_parse(&crate::level::uuid_string(u)), Some(u));
    assert_eq!(uuid_parse("1-2-3-4-5"), Some((1u128 << 96) | (2u128 << 80) | (3u128 << 64) | (4u128 << 48) | 5));
    assert_eq!(uuid_parse("Pig"), None);
    assert_eq!(uuid_parse("1-2-3-4"), None);
}

// ── cmp1030 S5: /kill @e[type=Pig] (r 없이) ──

#[test]
fn s5_kill_all_pigs_without_r() {
    let mut srv = test_server("sel-s5", 2);
    let p = add_player(&mut srv, 0.5, 4.0, 0.5);
    let pigs: Vec<usize> = [30.0, 35.0, -40.0].iter().map(|&x| mob(&mut srv, Kind::Pig, x, 3.5)).collect();
    let cow = mob(&mut srv, Kind::Cow, 10.0, 3.5);
    // 고르기 자체는 예전에도 세 마리를 냈다 — 문제는 kill 이 대상 하나만 받는데 펼치기가 없던 것
    assert_eq!(pick(&srv, Some(p), "@e[type=Pig]").len(), 3);
    let src = crate::cmd::source(&srv, Some(p));
    let out = crate::cmd::run_at_perm(&mut srv, Some(p), None, "kill @e[type=Pig]", src);
    assert_eq!(out.iter().filter(|l| l.contains("commands.kill.successful")).count(), 3, "{out:?}");
    assert!(!out.iter().any(|l| l.contains("cannot be found")), "{out:?}");
    for i in pigs {
        assert!(srv.mobs.list[i].health <= 0.0 || srv.mobs.list[i].removed);
    }
    assert!(srv.mobs.list[cow].health > 0.0);
    // 정품 j.a: AFFECTED_ENTITIES = 목록 크기, SUCCESS_COUNT = 성공한 실행 수
    assert_eq!(srv.stat_counts[1], 3);
    assert_eq!(srv.stat_success, Some(3));
    // 돼지가 없으면 한 번도 안 부르고 아무 줄도 없다
    let out = crate::cmd::run_at_perm(&mut srv, Some(p), None, "kill @e[type=Pig]", src);
    assert!(out.is_empty(), "{out:?}");
    // 잘못된 type: 빨강 commands.generic.entity.invalidType [pig] 직접 줄 하나
    let out = crate::cmd::run_at_perm(&mut srv, Some(p), None, "kill @e[type=pig]", src);
    assert_eq!(out, vec!["\u{1}D{\"color\":\"red\",\"translate\":\"commands.generic.entity.invalidType\",\"with\":[\"pig\"]}".to_string()]);
}

// ── o.a(map, kind): type ──

#[test]
fn type_only_applies_to_e_and_typed_r() {
    let mut srv = test_server("sel-type", 2);
    let p = add_player(&mut srv, 0.5, 4.0, 0.5);
    let pig = mob(&mut srv, Kind::Pig, 3.0, 0.5);
    let pz = mob(&mut srv, Kind::PigZombie, 6.0, 0.5);
    // @p·@a 는 type 을 무시하고 플레이어만
    assert_eq!(pick(&srv, None, "@p[type=Pig]"), vec![Target::Player(p)]);
    assert_eq!(pick(&srv, None, "@a[type=Pig]"), vec![Target::Player(p)]);
    // @r 은 type 이 있으면 엔티티 전체에서
    assert_eq!(pick(&srv, None, "@r[type=Pig]"), vec![Target::Mob(pig)]);
    assert_eq!(pick(&srv, None, "@r"), vec![Target::Player(p)]);
    // 등록 이름 (PigZombie), 대소문자 구분
    assert_eq!(pick(&srv, None, "@e[type=PigZombie]"), vec![Target::Mob(pz)]);
    assert!(pick(&srv, None, "@e[type=pigzombie]").is_empty());
    assert!(type_error(&sel("@e[type=!pig]")).is_some());
    assert!(type_error(&sel("@e[type=Item]")).is_none());
    // !Pig: 플레이어·좀비피그맨, 가까운 순
    assert_eq!(pick(&srv, None, "@e[type=!Pig]"), vec![Target::Player(p), Target::Mob(pz)]);
    assert_eq!(pick(&srv, None, "@e[type=Player]"), vec![Target::Player(p)]);
    // 정품 e_(): 번역 이름
    assert_eq!(Target::Mob(pz).name(&srv), "Zombie Pigman");
    assert!(parse("@e[name=Zombie Pigman]").unwrap().is_none());
}

// ── 정렬·c·보낸 사람 ──

#[test]
fn sort_count_and_sender() {
    let mut srv = test_server("sel-sort", 2);
    let a = add_player(&mut srv, 0.5, 4.0, 0.5);
    let b = add_player(&mut srv, 5.5, 4.0, 0.5);
    let c = add_player(&mut srv, 20.5, 4.0, 0.5);
    let pig = mob(&mut srv, Kind::Pig, 2.5, 0.5);
    assert_eq!(pick(&srv, None, "@a"), vec![Target::Player(a), Target::Player(b), Target::Player(c)]);
    assert_eq!(pick(&srv, None, "@e"), vec![Target::Player(a), Target::Mob(pig), Target::Player(b), Target::Player(c)]);
    assert_eq!(pick(&srv, None, "@e[c=2]"), vec![Target::Player(a), Target::Mob(pig)]);
    // c 음수: 뒤집고 |c| 개 (가장 먼 것부터)
    assert_eq!(pick(&srv, None, "@a[c=-2]"), vec![Target::Player(c), Target::Player(b)]);
    assert_eq!(pick(&srv, None, "@p"), vec![Target::Player(a)]);
    // 보낸 사람이 목록에 있고 c==1 이면 가깝지 않아도 보낸 사람 (정품 o.a(list,...) 의 m.f())
    assert_eq!(pick(&srv, Some(c), "@p"), vec![Target::Player(c)]);
    assert_eq!(pick(&srv, Some(c), "@p[r=3]"), vec![Target::Player(a)]);
    // 위치 인자는 거리 기준을 옮긴다
    assert_eq!(pick(&srv, None, "@p[x=21,y=4,z=0]"), vec![Target::Player(c)]);
    // c=0 은 전부
    assert_eq!(pick(&srv, None, "@p[c=0]").len(), 3);
}

#[test]
fn dead_players_only_in_a() {
    let mut srv = test_server("sel-dead", 2);
    let a = add_player(&mut srv, 0.5, 4.0, 0.5);
    let b = add_player(&mut srv, 3.5, 4.0, 0.5);
    srv.players[a].health = 0.0;
    srv.players[a].dead = true;
    // po.a (살아 있음) 은 @a 에 안 붙는다
    assert_eq!(pick(&srv, None, "@a"), vec![Target::Player(a), Target::Player(b)]);
    assert_eq!(pick(&srv, None, "@p"), vec![Target::Player(b)]);
    assert_eq!(pick(&srv, None, "@e"), vec![Target::Player(b)]);
}

// ── r / rm ──

#[test]
fn radius_uses_block_center_and_int_cast() {
    let mut srv = test_server("sel-r", 2);
    // 원점 블록 (0,4,0) 가운데 (0.5,4.5,0.5). 플레이어 (3.5,4,0.5): 거리² 9.25 → (int) 9
    let p = add_player(&mut srv, 3.5, 4.0, 0.5);
    assert_eq!(pick(&srv, None, "@a[r=3]"), vec![Target::Player(p)]);
    assert!(pick(&srv, None, "@a[r=2]").is_empty());
    assert_eq!(pick(&srv, None, "@a[rm=3]"), vec![Target::Player(p)]);
    assert!(pick(&srv, None, "@a[rm=4]").is_empty());
    // r 음수는 없는 것과 같다
    assert_eq!(pick(&srv, None, "@a[r=-1]").len(), 1);
    // 위치 인자 x,y,z,r 순서
    assert_eq!(pick(&srv, None, "@a[3,4,0,0]"), vec![Target::Player(p)]);
    // 몹: 상자(엔티티 AABB) + 거리
    let pig = mob(&mut srv, Kind::Pig, 0.5, 5.5);
    assert_eq!(pick(&srv, None, "@e[type=Pig,r=5]"), vec![Target::Mob(pig)]);
    assert!(pick(&srv, None, "@e[type=Pig,r=4]").is_empty());
}

// ── dx/dy/dz ──

#[test]
fn volume_box() {
    let mut srv = test_server("sel-dx", 2);
    let p = add_player(&mut srv, 2.5, 4.0, 2.5);
    let pig = mob(&mut srv, Kind::Pig, 4.5, 2.5);
    // 상자 (0,4,0)-(3,5,3): 플레이어 발 자리 안
    assert_eq!(pick(&srv, None, "@a[x=0,y=4,z=0,dx=2,dy=0,dz=2]"), vec![Target::Player(p)]);
    assert!(pick(&srv, None, "@a[x=0,y=4,z=0,dx=1,dy=0,dz=1]").is_empty());
    // 음수 dx: (x+dx .. x+1)
    assert_eq!(pick(&srv, None, "@a[x=4,y=4,z=4,dx=-2,dy=0,dz=-2]"), vec![Target::Player(p)]);
    // @e 는 엔티티 AABB 와 겹침 (돼지 폭 0.9: 4.05..4.95, 상자 0..4 이면 안 겹침, 0..5 이면 겹침)
    assert!(!pick(&srv, None, "@e[type=Pig,x=0,y=4,z=0,dx=3,dy=0,dz=3]").contains(&Target::Mob(pig)));
    assert!(pick(&srv, None, "@e[type=Pig,x=0,y=4,z=0,dx=4,dy=0,dz=3]").contains(&Target::Mob(pig)));
}

// ── m / l / lm / name / team / score / rx / ry ──

#[test]
fn mode_level_name() {
    let mut srv = test_server("sel-m", 2);
    let a = add_player(&mut srv, 0.5, 4.0, 0.5);
    let b = add_player(&mut srv, 2.5, 4.0, 0.5);
    srv.players[a].mode = 0;
    srv.players[b].mode = 1;
    srv.players[a].xp_level = 5;
    srv.players[b].xp_level = 30;
    // 정품 기본값 -1 (NOT_SET): m=0 은 서바이벌만
    assert_eq!(pick(&srv, None, "@a[m=0]"), vec![Target::Player(a)]);
    assert_eq!(pick(&srv, None, "@a[m=1]"), vec![Target::Player(b)]);
    assert_eq!(pick(&srv, None, "@a[m=c]").len(), 2);
    assert_eq!(pick(&srv, None, "@a[lm=10]"), vec![Target::Player(b)]);
    assert_eq!(pick(&srv, None, "@a[l=10]"), vec![Target::Player(a)]);
    assert_eq!(pick(&srv, None, "@a[lm=5,l=5]"), vec![Target::Player(a)]);
    // l 이 있으면 몹은 빠진다
    mob(&mut srv, Kind::Pig, 1.0, 0.5);
    assert_eq!(pick(&srv, None, "@e[lm=0]").len(), 2);
    assert_eq!(pick(&srv, None, "@e[l=-1]").len(), 3);
    // 이름은 대소문자 구분, ! 는 반대
    assert_eq!(pick(&srv, None, "@a[name=p1]"), vec![Target::Player(b)]);
    assert!(pick(&srv, None, "@a[name=P1]").is_empty());
    assert_eq!(pick(&srv, None, "@a[name=!p1]"), vec![Target::Player(a)]);
    assert_eq!(pick(&srv, None, "@e[type=Pig,name=Pig]").len(), 1);
}

#[test]
fn team_and_score() {
    let mut srv = test_server("sel-score", 2);
    let a = add_player(&mut srv, 0.5, 4.0, 0.5);
    let b = add_player(&mut srv, 2.5, 4.0, 0.5);
    let pig = mob(&mut srv, Kind::Pig, 1.0, 0.5);
    for l in ["scoreboard objectives add k dummy", "scoreboard players set p0 k 3", "scoreboard players set p1 k 8", "scoreboard teams add red", "scoreboard teams join red p1"] {
        crate::cmd::run(&mut srv, None, l);
    }
    let pu = Target::Mob(pig).uuid_name(&srv);
    crate::cmd::run(&mut srv, None, &format!("scoreboard players set {pu} k 5"));
    crate::cmd::run(&mut srv, None, &format!("scoreboard teams join red {pu}"));
    assert_eq!(pick(&srv, None, "@a[score_k=5]"), vec![Target::Player(a)]);
    assert_eq!(pick(&srv, None, "@a[score_k_min=5]"), vec![Target::Player(b)]);
    assert_eq!(pick(&srv, None, "@e[score_k_min=4,score_k=6]"), vec![Target::Mob(pig)]);
    // 없는 목표 → 아무도
    assert!(pick(&srv, None, "@a[score_zz=100]").is_empty());
    // 팀: 몹은 UUID 로 든다, team= (빈 값) 은 팀 없는 것
    assert_eq!(pick(&srv, None, "@e[team=red]"), vec![Target::Mob(pig), Target::Player(b)]);
    assert_eq!(pick(&srv, None, "@e[team=!red]"), vec![Target::Player(a)]);
    assert_eq!(pick(&srv, None, "@a[team=]"), vec![Target::Player(a)]);
}

#[test]
fn rotation() {
    let mut srv = test_server("sel-rot", 2);
    let a = add_player(&mut srv, 0.5, 4.0, 0.5);
    let b = add_player(&mut srv, 2.5, 4.0, 0.5);
    srv.players[a].yaw = 90.0;
    srv.players[a].pitch = -30.0;
    srv.players[b].yaw = -90.0; // o.a(-90) = 270
    srv.players[b].pitch = 45.0;
    assert_eq!(pick(&srv, None, "@a[rym=80,ry=100]"), vec![Target::Player(a)]);
    assert_eq!(pick(&srv, None, "@a[rym=260,ry=280]"), vec![Target::Player(b)]);
    // ry 만: rym 기본 0
    assert_eq!(pick(&srv, None, "@a[ry=100]"), vec![Target::Player(a)]);
    // rx: -30 → 330. rxm=-45(→315) rx=0 은 감싸는 구간 315..359,0
    assert_eq!(pick(&srv, None, "@a[rxm=-45,rx=0]"), vec![Target::Player(a)]);
    assert_eq!(pick(&srv, None, "@a[rxm=40,rx=50]"), vec![Target::Player(b)]);
    // 160 이상은 -360: ry=170 → -190 → 170 (한 바퀴 돌아 같은 값)
    assert_eq!(norm_angle(170), 170);
    assert_eq!(norm_angle(-190), 170);
    assert_eq!(norm_angle(359), 359);
    assert_eq!(norm_angle(720), 0);
}

// ── 이름 자리에 UUID (펼친 뒤 명령 본체가 받는 값) ──

#[test]
fn uuid_names_resolve() {
    let mut srv = test_server("sel-uuid", 2);
    let a = add_player(&mut srv, 0.5, 4.0, 0.5);
    let pig = mob(&mut srv, Kind::Pig, 1.0, 0.5);
    let au = Target::Player(a).uuid_name(&srv);
    let pu = Target::Mob(pig).uuid_name(&srv);
    let src = (0.5, 4.0, 0.5);
    assert_eq!(one_player(&srv, None, src, &au), Ok(a));
    assert_eq!(one_entity(&srv, None, src, &au), Ok(Target::Player(a)));
    assert_eq!(one_entity(&srv, None, src, &pu), Ok(Target::Mob(pig)));
    assert!(one_player(&srv, None, src, &pu).is_err());
    // players(): @e[c=1] 은 플레이어만 모은 뒤 개수를 자른다 (돼지가 더 가까워도 플레이어)
    srv.players[a].x = 5.5;
    assert_eq!(players(&srv, None, src, "@e[c=1]"), Ok(vec![a]));
    assert_eq!(pick(&srv, None, "@e[c=1]"), vec![Target::Mob(pig)]);
}

#[test]
fn gamemode_expands_over_all_players() {
    let mut srv = test_server("sel-gm", 2);
    let a = add_player(&mut srv, 0.5, 4.0, 0.5);
    let b = add_player(&mut srv, 9.5, 4.0, 0.5);
    let out = crate::cmd::run_at_perm(&mut srv, Some(a), None, "gamemode 1 @a", (0.5, 4.0, 0.5));
    assert_eq!((srv.players[a].mode, srv.players[b].mode), (1, 1), "{out:?}");
    assert_eq!(srv.stat_success, Some(2));
}

// ── 1.7.10 ad / oi.a (플레이어만) ──

struct V17;
impl V17 {
    fn on() -> V17 {
        crate::ver::set_current(crate::ver::SrvVer::V1_7_10);
        V17
    }
}
impl Drop for V17 {
    fn drop(&mut self) {
        crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
    }
}

fn pick17(srv: &Server, s: &str) -> Option<Vec<usize>> {
    select17(srv, (0.5, 4.0, 0.5), &sel(s))
}

#[test]
fn v17_regex_parf() {
    let _v = V17::on();
    // ad.a: [parf] — @e 는 이름 취급, @f 는 모양만 맞는다
    assert!(is_selector("@f"));
    assert!(!is_selector("@e"));
    assert!(!is_selector("@e[type=Pig]"));
    assert!(multi("@a"));
    assert!(!multi("@p"));
    assert!(!multi("@f"));
    assert!(multi("@f[c=2]"));
    // type 인자는 1.7 에 없다
    assert!(type_error(&sel("@a[type=Nope]")).is_none());
    drop(_v);
    assert!(is_selector("@e"));
    assert!(!is_selector("@f"));
}

#[test]
fn v17_select_players() {
    let _v = V17::on();
    let mut srv = test_server("sel17", 2);
    let a = add_player(&mut srv, 0.5, 4.0, 0.5);
    let b = add_player(&mut srv, 5.5, 4.0, 0.5);
    let c = add_player(&mut srv, 2.5, 4.0, 0.5);
    mob(&mut srv, Kind::Pig, 1.0, 0.5);
    // @f → null
    assert_eq!(pick17(&srv, "@f"), None);
    // @a: 가까운 차례 (ln), 몹 없음
    assert_eq!(pick17(&srv, "@a").unwrap(), vec![a, c, b]);
    assert_eq!(select(&srv, None, (0.5, 4.0, 0.5), &sel("@a")), vec![Target::Player(a), Target::Player(c), Target::Player(b)]);
    // @p: c=1, @p[c=-1]: 뒤집어 가장 먼 것
    assert_eq!(pick17(&srv, "@p").unwrap(), vec![a]);
    assert_eq!(pick17(&srv, "@p[c=-1]").unwrap(), vec![b]);
    assert_eq!(pick17(&srv, "@a[c=2]").unwrap(), vec![a, c]);
    // r: int 좌표 (0,4,0) 에서 플레이어 (floor x, floor(y+0.5), floor z) 까지 거리 제곱 ≤ r²
    // c 는 (2,4,0) → 4, b 는 (5,4,0) → 25
    assert_eq!(pick17(&srv, "@a[r=2]").unwrap(), vec![a, c]);
    assert_eq!(pick17(&srv, "@a[r=4]").unwrap(), vec![a, c]);
    assert_eq!(pick17(&srv, "@a[r=5]").unwrap(), vec![a, c, b]);
    assert_eq!(pick17(&srv, "@a[rm=3]").unwrap(), vec![b]);
    // 0 은 거르지 않는다 (var2 > 0 || var3 > 0)
    assert_eq!(pick17(&srv, "@a[r=0]").unwrap().len(), 3);
    // 자리 인자
    assert_eq!(pick17(&srv, "@p[5,4,0]").unwrap(), vec![b]);
    // 이름: equalsIgnoreCase
    assert_eq!(pick17(&srv, "@a[name=P1]").unwrap(), vec![b]);
    assert_eq!(pick17(&srv, "@a[name=!p1]").unwrap(), vec![a, c]);
    // 레벨: lm 기본 0 (거르지 않음), l 기본 MAX
    srv.players[b].xp_level = 30;
    assert_eq!(pick17(&srv, "@a[lm=10]").unwrap(), vec![b]);
    assert_eq!(pick17(&srv, "@a[l=10]").unwrap(), vec![a, c]);
    // 1.8 은 l=-1 을 '없음' 으로 보지만 1.7 은 lvl <= -1 → 아무도
    assert!(pick17(&srv, "@a[l=-1]").unwrap().is_empty());
    // 모드
    srv.players[c].mode = 1;
    assert_eq!(pick17(&srv, "@a[m=1]").unwrap(), vec![c]);
    // @r: c 개 (기본 1)
    assert_eq!(pick17(&srv, "@r").unwrap().len(), 1);
    assert_eq!(pick17(&srv, "@r[c=5]").unwrap().len(), 3);
}

#[test]
fn v17_team_and_score() {
    let _v = V17::on();
    let mut srv = test_server("sel17-score", 2);
    let a = add_player(&mut srv, 0.5, 4.0, 0.5);
    let b = add_player(&mut srv, 2.5, 4.0, 0.5);
    for l in ["scoreboard objectives add k dummy", "scoreboard players set p1 k 8", "scoreboard teams add red", "scoreboard teams join red p1"] {
        crate::cmd::run(&mut srv, None, l);
    }
    // 점수가 없으면 0 으로 친다 (bac.a 가 만든다)
    assert_eq!(pick17(&srv, "@a[score_k=5]").unwrap(), vec![a]);
    assert_eq!(pick17(&srv, "@a[score_k_min=5]").unwrap(), vec![b]);
    assert!(pick17(&srv, "@a[score_zz=100]").unwrap().is_empty());
    // 팀: 대소문자 무시, 팀 없음 = ""
    assert_eq!(pick17(&srv, "@a[team=RED]").unwrap(), vec![b]);
    assert_eq!(pick17(&srv, "@a[team=!red]").unwrap(), vec![a]);
    assert_eq!(pick17(&srv, "@a[team=]").unwrap(), vec![a]);
}

#[test]
fn v17_user_index() {
    let _v = V17::on();
    // 1.7.10 각 명령 a(String[], int) 대조
    assert_eq!(expand_index("kill", &["@a"]), None);
    assert_eq!(expand_index("gamemode", &["1", "@a"]), Some(1));
    assert_eq!(expand_index("achievement", &["give", "x", "@a"]), Some(2));
    assert_eq!(expand_index("scoreboard", &["players", "set", "@a", "k", "1"]), Some(2));
    assert_eq!(expand_index("scoreboard", &["players", "operation", "a", "k", "+=", "@a", "k"]), None);
    assert_eq!(expand_index("scoreboard", &["teams", "join", "red", "@a"]), Some(3));
    assert_eq!(expand_index("scoreboard", &["teams", "leave", "@a"]), Some(2));
    assert_eq!(expand_index("tp", &["@a", "0", "0", "0"]), Some(0));
    assert_eq!(expand_index("tp", &["@f[c=2]", "0", "0", "0"]), Some(0));
}
