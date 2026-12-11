//! ---- raid1165 ---- 1.16.5 습격·벌집·종 단위 시험. `cargo test --release --lib raid`
//! 숫자는 정품 1.16.5 bhb Raid · bhd Raids · bhc Raider · ccg BeehiveBlockEntity · cch BellBlockEntity 에서.

use super::raid::{self, BarName, Status};
use super::*;
use crate::mob::{self as mobmod, Kind};
use crate::server::{test_server, Server};
use crate::ver::{set_current, SrvVer};

fn srv16(tag: &str, difficulty: u8) -> Server {
    set_current(SrvVer::V1_16_5);
    raid::clear();
    super::hive::clear_live();
    let mut s = test_server(tag, difficulty);
    s.props.ver = SrvVer::V1_16_5;
    // test_server 는 엔드(1) 세계 — 습격 파일·밤 판정을 겉세계로 보려고 0
    s.world.dim = 0;
    for cx in -9..=9 {
        for cz in -9..=9 {
            s.world.load_chunk(cx, cz);
        }
    }
    s
}

fn add_player(srv: &mut Server, x: f64, y: f64, z: f64) -> usize {
    let (conn, rx) = crate::conn::Conn::test();
    std::mem::forget(rx);
    let eid = 1000 + srv.players.len() as i32;
    let mut p = crate::player::Player::new(eid, format!("p{eid}"), eid as u128, conn);
    p.joined = true;
    p.x = x;
    p.y = y;
    p.z = z;
    p.on_ground = true;
    srv.players.push(p);
    srv.players.len() - 1
}

fn ground(srv: &Server) -> i32 {
    (0..80).rev().find(|&y| srv.world.get(0, y, 0) >> 4 != 0).map(|y| y + 1).unwrap()
}

fn ext(name: &str) -> u16 {
    crate::flat::block(name).unwrap_or_else(|| panic!("{name}")).raw(0)
}

/// 종 + 주민 하나 = 마을 (poi.rs 근사: 48 안 주민이 있으면 차 있음)
fn village(srv: &mut Server) -> (i32, i32, i32) {
    let y = ground(srv);
    srv.world.set(0, y, 0, ext("bell"));
    mobmod::summon(srv, Kind::Villager, 3.5, y as f64, 0.5);
    (0, y, 0)
}

#[test]
fn raid_tables_match_vanilla() {
    // bhb.a(aor) getNumGroups: 쉬움 3 · 보통 5 · 어려움 7 (평화 0)
    assert_eq!([raid::num_groups(0), raid::num_groups(1), raid::num_groups(2), raid::num_groups(3)], [0, 3, 5, 7]);
    // bhb.b RaiderType 파도 수 (0 번 칸 = 파도 0)
    let w: Vec<(Kind, [i32; 8])> = raid::WAVES.to_vec();
    assert_eq!(w[0], (Kind::Vindicator, [0, 0, 2, 0, 1, 4, 2, 5]));
    assert_eq!(w[1], (Kind::Evoker, [0, 0, 0, 0, 0, 1, 1, 2]));
    assert_eq!(w[2].1, [0, 4, 3, 3, 4, 4, 4, 2]);
    assert_eq!(w[3], (Kind::Witch, [0, 0, 0, 0, 3, 0, 0, 1]));
    assert_eq!(w[4].1, [0, 0, 0, 1, 0, 1, 0, 2]);
}

#[test]
fn bar_names_json() {
    assert_eq!(BarName::Raid.json(), r#"{"translate":"event.minecraft.raid"}"#);
    assert_eq!(BarName::Remaining(2).json(), r#"{"extra":[{"text":" - "},{"translate":"event.minecraft.raid.raiders_remaining","with":["2"]}],"translate":"event.minecraft.raid"}"#);
    assert!(BarName::Victory.json().contains("event.minecraft.raid.victory"));
    assert!(BarName::Defeat.json().contains("event.minecraft.raid.defeat"));
}

#[test]
fn ominous_banner_matches_vanilla() {
    let it = raid::ominous_banner();
    assert_eq!((it.id, it.damage), (425, 15));
    let t = it.tag.as_ref().unwrap();
    assert_eq!(t.int("HideFlags"), 32);
    let pats = t.compound("BlockEntityTag").unwrap().list("Patterns");
    let got: Vec<(String, i64)> = pats.iter().filter_map(|p| p.compound()).map(|c| (c.str("Pattern").to_string(), c.int("Color"))).collect();
    // 1.16 색 (cyan 9 · light_gray 8 · gray 7 · black 15) → 1.8 염료 번호 15 − 색
    let want = [("mr", 6), ("bs", 7), ("cs", 8), ("bo", 7), ("ms", 0), ("hh", 7), ("mc", 7), ("bo", 0)];
    assert_eq!(got.len(), 8);
    for (g, w) in got.iter().zip(want) {
        assert_eq!((g.0.as_str(), g.1), w);
    }
    assert!(raid::is_ominous(&it));
}

#[test]
fn bad_omen_starts_raid_in_village() {
    let mut srv = srv16("raid-start", 2);
    let c = village(&mut srv);
    let i = add_player(&mut srv, 1.5, c.1 as f64, 1.5);
    crate::potion::add(&mut srv, i, crate::potion::Effect { id: 31, amp: 0, dur: 6000, ambient: false, particles: true });
    assert!(raid::is_village(&srv, c), "종 + 주민 = 마을");
    let id = raid::create_or_extend(&mut srv, i).expect("습격");
    assert!(!crate::potion::has(&srv, i, 31), "absorbBadOmen 이 효과를 지움");
    let (omen, groups, cd, ng) = raid::with_raids(0, |rs| {
        let r = &rs.list[&id];
        (r.bad_omen, r.groups, r.cooldown, r.num_groups)
    });
    assert_eq!((omen, groups, cd, ng), (1, 0, 300, 5), "보통: 파도 5 · 준비 300 틱 · 나쁜 징조 1");
    // 300 틱 준비 → 첫 파도
    for _ in 0..320 {
        srv.tick += 1;
        raid::tick(&mut srv);
    }
    let (groups, alive, started) = raid::with_raids(0, |rs| {
        let r = &rs.list[&id];
        (r.groups, r.alive(), r.started)
    });
    assert_eq!(groups, 1, "첫 파도");
    assert!(started);
    // 파도 1 (보통): 약탈자 4 + rand(2) · 변명자 0 + rand(2)
    let pill = srv.mobs.list.iter().filter(|m| m.kind == Kind::M16(super::m16::N16::Pillager)).count();
    let vind = srv.mobs.list.iter().filter(|m| m.kind == Kind::Vindicator).count();
    assert!((4..=5).contains(&pill), "약탈자 {pill}");
    assert!(vind <= 1, "변명자 {vind}");
    assert_eq!(alive as usize, pill + vind);
    // 대장 하나 (불길한 깃발 머리)
    let leaders = srv.mobs.list.iter().filter(|m| m.equipment[4].as_ref().is_some_and(raid::is_ominous)).count();
    assert_eq!(leaders, 1);
    // 습격자 몹 NBT
    let m = srv.mobs.list.iter().find(|m| raid::is_raider(m.kind)).unwrap();
    let t = super::store::write(m);
    assert_eq!(t.int("RaidId"), id as i64);
    assert_eq!(t.int("Wave"), 1);
    assert!(t.boolean("CanJoinRaid"));
}

#[test]
fn raid_save_round_trip() {
    let mut srv = srv16("raid-save", 2);
    let c = village(&mut srv);
    let i = add_player(&mut srv, 1.5, c.1 as f64, 1.5);
    crate::potion::add(&mut srv, i, crate::potion::Effect { id: 31, amp: 2, dur: 6000, ambient: false, particles: true });
    let id = raid::create_or_extend(&mut srv, i).unwrap();
    raid::save(&mut srv);
    let path = srv.level.dir.join("data").join("raids.dat");
    let root = crate::nbt::read_gzip(&std::fs::read(&path).unwrap()).unwrap();
    let d = root.compound("data").unwrap();
    assert_eq!(d.int("NextAvailableID") as i32, id);
    let r = d.list("Raids")[0].compound().unwrap();
    assert_eq!(r.int("BadOmenLevel"), 3, "세기 2 → 단계 +3");
    assert_eq!(r.int("NumGroups"), 5);
    assert_eq!(r.str("Status"), "ongoing");
    assert_eq!(r.int("PreRaidTicks"), 300);
}

#[test]
fn peaceful_stops_raid() {
    let mut srv = srv16("raid-peace", 2);
    let c = village(&mut srv);
    let i = add_player(&mut srv, 1.5, c.1 as f64, 1.5);
    crate::potion::add(&mut srv, i, crate::potion::Effect { id: 31, amp: 0, dur: 6000, ambient: false, particles: true });
    let id = raid::create_or_extend(&mut srv, i).unwrap();
    srv.level.data.set("Difficulty", crate::nbt::Tag::Byte(0));
    // bhb.o: 평화로움 → stop · bhd.a: 멈춘 습격은 다음 틱에 지움
    raid::tick(&mut srv);
    assert_eq!(raid::with_raids(0, |rs| rs.list.get(&id).map(|r| r.status)), Some(Status::Stopped));
    raid::tick(&mut srv);
    assert!(raid::with_raids(0, |rs| rs.list.get(&id).is_none()), "다음 틱에 지움");
}

#[test]
fn raids_only_on_1165() {
    set_current(SrvVer::V1_12_2);
    let mut s = test_server("raid-1122", 2);
    s.props.ver = SrvVer::V1_12_2;
    let m = Mob::new(Kind::Vindicator, 0.0, 5.0, 0.0, 1);
    assert!(!m.tasks.entries.iter().any(|e| matches!(e.task, super::ai::Task::M16(super::m16::T16::Raid(_)))), "1.12 습격자에 습격 goal 없음");
    raid::tick(&mut s);
    assert!(!s.level.dir.join("data").join("raids.dat").exists());
}

// ───────── 벌집 (ccg · buk) ─────────

fn hive_at(srv: &mut Server, honey: i32) -> (i32, i32, i32) {
    let y = ground(srv);
    let b = crate::flat::block("beehive").unwrap();
    let i = b.with(0, "facing", "south");
    let i = b.with(i, "honey_level", &honey.to_string());
    srv.world.set(0, y + 1, 0, b.raw(i));
    srv.level.set_time(srv.world.time, 6000);
    (0, y + 1, 0)
}

#[test]
fn hive_enter_and_release() {
    let mut srv = srv16("hive-cycle", 2);
    let p = hive_at(&mut srv, 0);
    let bee = mobmod::summon(&mut srv, Kind::M16(super::m16::N16::Bee), 0.5, p.1 as f64, 2.5);
    assert!(super::hive::add_occupant(&mut srv, bee, p, false));
    assert_eq!(super::hive::occupants(&srv.world, p), 1);
    let row = super::hive::tile(&srv.world, p).unwrap().list("Bees")[0].compound().unwrap().clone();
    assert_eq!(row.int("MinOccupationTicks"), 600, "꿀 없으면 600");
    assert!(!row.compound("EntityData").unwrap().has("UUID"), "removeIgnoredBeeTags: UUID 뺌");
    assert!(srv.mobs.list.iter().find(|m| m.eid == bee).is_none_or(|m| m.removed));
    // 600 틱까지는 안에, 601 번째 틱 뒤(머문 틱 > 600)에 나옴
    for _ in 0..601 {
        super::hive::tick(&mut srv);
    }
    assert_eq!(super::hive::occupants(&srv.world, p), 1);
    super::hive::tick(&mut srv);
    assert_eq!(super::hive::occupants(&srv.world, p), 0, "나옴");
    let out = srv.mobs.list.iter().filter(|m| m.kind == Kind::M16(super::m16::N16::Bee) && !m.removed).count();
    assert_eq!(out, 1);
    assert_eq!(super::hive::honey(srv.world.get(p.0, p.1, p.2)), 0, "꿀 없이 나오면 꿀 단계 그대로");
}

#[test]
fn hive_nectar_adds_honey() {
    let mut srv = srv16("hive-honey", 2);
    let p = hive_at(&mut srv, 4);
    let bee = mobmod::summon(&mut srv, Kind::M16(super::m16::N16::Bee), 0.5, p.1 as f64, 2.5);
    let k = srv.mobs.list.iter().position(|m| m.eid == bee).unwrap();
    super::bee::set_nectar(&mut srv.mobs.list[k], true);
    assert!(super::hive::add_occupant(&mut srv, bee, p, true));
    let row = super::hive::tile(&srv.world, p).unwrap().list("Bees")[0].compound().unwrap().clone();
    assert_eq!(row.int("MinOccupationTicks"), 2400, "꿀 있으면 2400");
    for _ in 0..2402 {
        super::hive::tick(&mut srv);
    }
    assert_eq!(super::hive::occupants(&srv.world, p), 0);
    // 꿀 있는 벌이 나오면 꿀 단계 +1 (1/100 로 +2, 5 를 넘지 않음)
    assert_eq!(super::hive::honey(srv.world.get(p.0, p.1, p.2)), 5);
}

#[test]
fn hive_night_keeps_bees() {
    let mut srv = srv16("hive-night", 2);
    let p = hive_at(&mut srv, 0);
    srv.level.set_time(srv.world.time, 18000);
    let bee = mobmod::summon(&mut srv, Kind::M16(super::m16::N16::Bee), 0.5, p.1 as f64, 2.5);
    assert!(super::hive::add_occupant(&mut srv, bee, p, false));
    for _ in 0..700 {
        super::hive::tick(&mut srv);
    }
    assert_eq!(super::hive::occupants(&srv.world, p), 1, "밤엔 안 나옴");
}

#[test]
fn hive_full_at_three() {
    let mut srv = srv16("hive-full", 2);
    let p = hive_at(&mut srv, 0);
    for k in 0..4 {
        let bee = mobmod::summon(&mut srv, Kind::M16(super::m16::N16::Bee), 0.5, p.1 as f64, 2.5 + k as f64);
        assert_eq!(super::hive::add_occupant(&mut srv, bee, p, false), k < 3, "벌 {k}");
    }
    assert!(super::hive::full(&srv.world, p));
}

#[test]
fn shears_harvest_honeycomb() {
    let mut srv = srv16("hive-shear", 2);
    let p = hive_at(&mut srv, 5);
    let i = add_player(&mut srv, 0.5, p.1 as f64, 2.5);
    srv.players[i].inv.main[0] = Some(crate::proto::Item::new(359, 1, 0));
    srv.players[i].inv.held = 0;
    assert!(super::hive::use_block(&mut srv, i, p));
    assert_eq!(super::hive::honey(srv.world.get(p.0, p.1, p.2)), 0);
    let hc = crate::flat::item_named("honeycomb").unwrap().id as i16;
    let combs: i32 = srv.entities.iter().filter_map(|e| match &e.kind { crate::entity::Kind::Item { item, .. } => Some(item), _ => None }).filter(|it| it.id == hc).map(|it| it.count as i32).sum();
    assert_eq!(combs, 3, "벌집 조각 3");
    assert_eq!(srv.players[i].inv.main[0].as_ref().map(|x| x.damage), Some(1), "가위 1 닳음");
}

#[test]
fn bottle_harvest_honey() {
    let mut srv = srv16("hive-bottle", 2);
    let p = hive_at(&mut srv, 5);
    let i = add_player(&mut srv, 0.5, p.1 as f64, 2.5);
    srv.players[i].inv.main[0] = Some(crate::proto::Item::new(374, 1, 0));
    srv.players[i].inv.held = 0;
    assert!(super::hive::use_block(&mut srv, i, p));
    let hb = crate::flat::item_named("honey_bottle").unwrap().id as i16;
    assert_eq!(srv.players[i].inv.main[0].as_ref().map(|x| x.id), Some(hb));
    // 꿀 5 미만이면 아무 일 없음
    assert!(!super::hive::use_block(&mut srv, i, p));
}

// ───────── 거북 알 (cbf · bax.a) ─────────

#[test]
fn turtle_egg_hatches_on_sand() {
    let mut srv = srv16("turtle-egg", 2);
    let y = ground(&srv);
    srv.world.set(0, y, 0, 12 << 4);
    let b = crate::flat::block("turtle_egg").unwrap();
    let i = b.with(b.with(0, "eggs", "3"), "hatch", "0");
    srv.world.set(0, y + 1, 0, b.raw(i));
    assert!(crate::randtick::ticks_randomly(b.id), "1.16.5 거북 알은 무작위 틱");
    let mut hatch_seen = vec![];
    for _ in 0..20000 {
        let raw = srv.world.get(0, y + 1, 0);
        if !super::turtle::is_egg(raw) {
            break;
        }
        let (bb, k) = crate::flat::ext(raw).unwrap();
        let h = bb.get(k, "hatch").unwrap().to_string();
        if hatch_seen.last() != Some(&h) {
            hatch_seen.push(h);
        }
        crate::randtick::random_tick(&mut srv, 0, y + 1, 0, raw);
    }
    assert_eq!(hatch_seen, ["0", "1", "2"], "hatch 0→1→2 뒤 부화");
    assert_eq!(srv.world.get(0, y + 1, 0) >> 4, 0, "블록 지움");
    let babies: Vec<&Mob> = srv.mobs.list.iter().filter(|m| super::turtle::is_turtle(m.kind)).collect();
    assert_eq!(babies.len(), 3, "알 수만큼");
    assert!(babies.iter().all(|m| m.child()));
    assert!(babies.iter().all(|m| super::m16::st(m).is_some_and(|s| s.home == (0, y + 1, 0))), "집 = 알 자리");
}

#[test]
fn turtle_egg_needs_sand() {
    let mut srv = srv16("turtle-nosand", 2);
    let y = ground(&srv);
    let b = crate::flat::block("turtle_egg").unwrap();
    srv.world.set(0, y, 0, b.raw(0));
    for _ in 0..5000 {
        let raw = srv.world.get(0, y, 0);
        crate::randtick::random_tick(&mut srv, 0, y, 0, raw);
    }
    assert!(super::turtle::is_egg(srv.world.get(0, y, 0)), "풀 위에선 안 깸");
}

#[test]
fn turtle_breed_gives_egg() {
    let _srv = srv16("turtle-breed", 2);
    let mut m = Mob::new(Kind::M16(super::m16::N16::Turtle), 0.0, 5.0, 0.0, 3);
    let mut fx = vec![];
    assert!(super::turtle::breed(&mut m, 99, &mut fx, true));
    assert!(super::m16::st(&m).unwrap().has_egg);
    assert!(!fx.iter().any(|f| matches!(f, Fx::Spawn(_))), "아기 안 만듦");
    assert!(m.tasks.entries.iter().any(|e| e.pri == 1 && matches!(e.task, super::ai::Task::M16(super::m16::T16::LayEgg(_)))));
}

// ───────── 4 단계: 처음 메타 기본 칸 · 처음 속성 (정품 실측 tools/raid1165/attrs.sh) ─────────

#[test]
fn first_meta_fills_vanilla_slots() {
    set_current(SrvVer::V1_16_5);
    use crate::v1165::meta::{convert_at, read16_pub, K16, M12};
    // 1.12 변명자(36): 깃발 0 · 체력(1.12 7) 만 있는 메타
    let v = vec![(0u8, M12::Byte(0)), (7, M12::Float(24.0))];
    let first = read16_pub(&convert_at(K16::Mob(36), &v, true).unwrap());
    let idx: Vec<u8> = first.iter().map(|x| x.0).collect();
    assert_eq!(idx, (0..=15).collect::<Vec<u8>>(), "정품 변명자 처음 메타 0..15 (습격자 15 축하)");
    assert!(first.contains(&(6, 18)), "6 = Pose 직렬화기 18");
    assert!(first.contains(&(13, 10)), "13 = 잠든 자리 OptionalBlockPos 10");
    // 처음이 아니면 채우지 않음
    let later = read16_pub(&crate::v1165::meta::convert(K16::Mob(36), &v).unwrap());
    assert_eq!(later.len(), 2);
    // 당나귀(31): 17 주인 · 18 상자 / 허스크(23): 16·17
    let d = read16_pub(&convert_at(K16::Mob(31), &v, true).unwrap());
    assert!(d.contains(&(17, 12)) && d.contains(&(18, 7)));
    let h = read16_pub(&convert_at(K16::Mob(23), &v, true).unwrap());
    assert!(h.contains(&(16, 1)) && h.contains(&(17, 7)));
    // 물체는 Entity 0..6 만
    let o = read16_pub(&convert_at(K16::Obj("arrow"), &[(0, M12::Byte(0))], true).unwrap());
    assert_eq!(o.iter().map(|x| x.0).collect::<Vec<_>>(), (0..=6).collect::<Vec<u8>>());
}

#[test]
fn first_attrs_match_vanilla_rule() {
    // attrs.sh 실측 (정품 1.16.5, 71 종): 생긴 틱 짝짓기 속성
    use crate::v1165::tables::attrs_created as c;
    assert!(c(92, 10.0, 0.2).is_empty(), "소: 없음 (첫 틱에 이동 속도만)");
    assert!(c(61, 20.0, 0.5).is_empty(), "블레이즈: 없음");
    assert!(c(super::m16::N16::Bee.net_id() as i32, 10.0, 0.3).is_empty(), "벌: 없음");
    assert_eq!(c(54, 20.0, 0.23), vec![("generic.movementSpeed", 0.23)], "좀비: 이동 속도");
    assert_eq!(c(super::m16::N16::Drowned.net_id() as i32, 20.0, 0.23).len(), 1, "드라운드");
    assert_eq!(c(100, 30.0, 0.225), vec![("generic.armor", 0.0)], "말: armor 0");
    assert_eq!(c(95, 8.0, 0.3), vec![("generic.maxHealth", 8.0)], "늑대: 최대 체력");
    assert_eq!(c(62, 4.0, 0.4)[1], ("generic.armor", 6.0), "마그마 크기 2 → armor 6");
}

/// 1.16.5 서버: 몹이 생긴 틱 짝짓기엔 소 속성 없음 · 다음 틱에 이동 속도만 (S20 하나) · 그 뒤 보는 사람은 짝짓기에 바로
#[test]
fn attrs_sent_after_first_tick() {
    let mut srv = srv16("raid-attrs", 2);
    let y = ground(&srv) as f64;
    let (conn, rx) = crate::conn::Conn::test();
    let mut p = crate::player::Player::new(2000, "w".into(), 2000, conn);
    p.joined = true;
    p.x = 0.5;
    p.y = y;
    p.z = 0.5;
    for cx in -9..=9 {
        for cz in -9..=9 {
            p.sent.insert((cx, cz));
        }
    }
    srv.players.push(p);
    mobmod::summon(&mut srv, Kind::Cow, 2.5, y, 2.5);
    let ids = |rx: &std::sync::mpsc::Receiver<crate::conn::Msg>| -> Vec<u8> { rx.try_iter().filter_map(|m| match m { crate::conn::Msg::Packet(b) => b.first().copied(), _ => None }).collect() };
    super::track::tick(&mut srv);
    let a = ids(&rx);
    assert!(a.contains(&0x0F) && !a.contains(&0x20), "생긴 틱: 몹은 보내고 속성은 안 보냄 {a:x?}");
    super::track::tick(&mut srv);
    let b = ids(&rx);
    assert_eq!(b.iter().filter(|&&x| x == 0x20).count(), 1, "첫 틱: 이동 속도 하나 {b:x?}");
    super::track::tick(&mut srv);
    assert!(!ids(&rx).contains(&0x20), "그 뒤엔 안 보냄");
}

/// cch.f·h·a(aqm): 울릴 때 48 상자 안을 잡아 두고, 5 틱 뒤 그중 32 안 습격자 → 울림 · 40 틱 뒤 48 안 발광 60.
/// 울릴 때 멀리 있던 습격자는 나중에 다가와도 안 셈 (정품 cmp4 실측: 60 칸 밖 파도 → 발광 없음).
#[test]
fn bell_uses_entities_caught_at_ring() {
    let mut srv = srv16("raid-bell", 2);
    let c = village(&mut srv);
    let y = c.1 as f64;
    mobmod::summon(&mut srv, Kind::M16(super::m16::N16::Pillager), 20.5, y, 0.5);
    mobmod::summon(&mut srv, Kind::M16(super::m16::N16::Pillager), 70.5, y, 0.5);
    let near = srv.mobs.list.iter().find(|m| m.b.pos.x < 30.0 && m.kind == Kind::M16(super::m16::N16::Pillager)).unwrap().eid;
    let far = srv.mobs.list.iter().find(|m| m.b.pos.x > 60.0).unwrap().eid;
    assert!(raid::ring(&mut srv, None, c));
    // 먼 쪽이 울린 뒤 가까이 와도 목록에 없음
    let m = srv.mobs.list.iter_mut().find(|m| m.eid == far).unwrap();
    m.b.pos.x = 10.5;
    for _ in 0..50 {
        srv.tick += 1;
        raid::tick(&mut srv);
    }
    let glow = |srv: &Server, e: i32| srv.mobs.list.iter().find(|m| m.eid == e).is_some_and(|m| super::effects::has(m, 24));
    assert!(glow(&srv, near), "잡힌 습격자 발광");
    assert!(!glow(&srv, far), "울릴 때 48 밖이면 발광 안 함");
}

fn kill_wave(srv: &mut Server, raid_id: i32, killer_eid: i32) -> usize {
    let eids: Vec<i32> = raid::with_raids(0, |rs| {
        rs.list.get(&raid_id).map(|r| r.raiders.values().flatten().copied().collect()).unwrap_or_default()
    });
    for &eid in &eids {
        if let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == eid) {
            m.health = 0.0;
            m.removed = true;
        }
        raid::apply(srv, raid::RaidFx::Died { eid, killer: Some(killer_eid) });
    }
    eids.len()
}

fn tick_raid(srv: &mut Server, n: usize) {
    for _ in 0..n {
        srv.tick += 1;
        raid::tick(srv);
    }
}

#[test]
fn raid_victory_awards_hero_of_the_village() {
    let mut srv = srv16("raid-victory", 1); // Easy = 3 waves
    let c = village(&mut srv);
    let i = add_player(&mut srv, 1.5, c.1 as f64, 1.5);
    let peid = srv.players[i].eid;
    crate::potion::add(&mut srv, i, crate::potion::Effect { id: 31, amp: 0, dur: 6000, ambient: false, particles: true });
    let id = raid::create_or_extend(&mut srv, i).unwrap();
    for w in 1..=3 {
        tick_raid(&mut srv, 310);
        let (groups, alive) = raid::with_raids(0, |rs| {
            let r = &rs.list[&id];
            (r.groups, r.alive())
        });
        assert_eq!(groups, w, "파도 {w}");
        assert!(alive > 0, "파도 {w} 습격자 존재");
        assert_eq!(kill_wave(&mut srv, id, peid) as i32, alive);
        assert_eq!(raid::with_raids(0, |rs| rs.list[&id].alive()), 0);
    }
    // postRaidTicks 40 + celebration 20
    tick_raid(&mut srv, 65);
    let (status, bar_name) = raid::with_raids(0, |rs| {
        let r = &rs.list[&id];
        (r.status, r.bar.name)
    });
    assert_eq!(status, Status::Victory);
    assert_eq!(bar_name, BarName::Victory);
    let hero = crate::potion::active(&srv, i).into_iter().find(|e| e.id == 32).expect("마을의 영웅(32)");
    assert_eq!((hero.amp, hero.dur), (0, 48000));
}

#[test]
fn raid_bonus_wave_for_bad_omen_gt_1() {
    let mut srv = srv16("raid-bonus", 1); // Easy = 3 waves + 1 bonus wave
    let c = village(&mut srv);
    let i = add_player(&mut srv, 1.5, c.1 as f64, 1.5);
    let peid = srv.players[i].eid;
    // amp 1 => bad_omen 2 => bonus wave enabled
    crate::potion::add(&mut srv, i, crate::potion::Effect { id: 31, amp: 1, dur: 6000, ambient: false, particles: true });
    let id = raid::create_or_extend(&mut srv, i).unwrap();
    for w in 1..=3 {
        tick_raid(&mut srv, 310);
        assert_eq!(raid::with_raids(0, |rs| rs.list[&id].groups), w);
        assert!(kill_wave(&mut srv, id, peid) > 0);
    }
    // 3파도 처치 후에도 보너스 파도(4파도)가 남아 있어 Ongoing
    tick_raid(&mut srv, 50);
    assert_eq!(raid::with_raids(0, |rs| rs.list[&id].status), Status::Ongoing);
    tick_raid(&mut srv, 270);
    assert_eq!(raid::with_raids(0, |rs| rs.list[&id].groups), 4, "보너스 파도 4");
    assert!(kill_wave(&mut srv, id, peid) > 0);
    tick_raid(&mut srv, 65);
    assert_eq!(raid::with_raids(0, |rs| rs.list[&id].status), Status::Victory);
    let hero = crate::potion::active(&srv, i).into_iter().find(|e| e.id == 32).expect("마을의 영웅 II");
    assert_eq!(hero.amp, 1);
}

#[test]
fn raid_loss_when_village_destroyed() {
    let mut srv = srv16("raid-loss", 2);
    let c = village(&mut srv);
    let i = add_player(&mut srv, 1.5, c.1 as f64, 1.5);
    crate::potion::add(&mut srv, i, crate::potion::Effect { id: 31, amp: 0, dur: 6000, ambient: false, particles: true });
    let id = raid::create_or_extend(&mut srv, i).unwrap();
    tick_raid(&mut srv, 310);
    assert_eq!(raid::with_raids(0, |rs| rs.list[&id].groups), 1);
    // 마을 종과 주민을 모두 제거
    srv.world.set(c.0, c.1, c.2, 0);
    for m in &mut srv.mobs.list {
        if m.kind == Kind::Villager {
            m.health = 0.0;
            m.removed = true;
        }
    }
    tick_raid(&mut srv, 25);
    let (status, bar_name) = raid::with_raids(0, |rs| {
        let r = &rs.list[&id];
        (r.status, r.bar.name)
    });
    assert_eq!(status, Status::Loss);
    assert_eq!(bar_name, BarName::Defeat);
}

#[test]
fn patrol_captain_death_grants_bad_omen_up_to_5() {
    let mut srv = srv16("raid-captain", 2);
    let y = ground(&srv) as f64;
    let i = add_player(&mut srv, 10.5, y, 10.5);
    let peid = srv.players[i].eid;
    for k in 0..6i32 {
        let eid = mobmod::summon(&mut srv, Kind::M16(super::m16::N16::Pillager), 12.5, y, 10.5);
        let m = srv.mobs.list.iter_mut().find(|m| m.eid == eid).unwrap();
        raid::set_patrol_leader(m);
        raid::apply(&mut srv, raid::RaidFx::Died { eid, killer: Some(peid) });
        let eff = crate::potion::active(&srv, i).into_iter().find(|e| e.id == 31).expect("나쁜 징조(31)");
        assert_eq!(eff.amp, k.min(4), "순찰 대장 {k}회 처치 → 세기 {}", k.min(4));
        assert_eq!(eff.dur, 120000);
        if let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == eid) {
            m.removed = true;
        }
    }
}

#[test]
fn pillager_raid_buffs_use_valid_crossbow_ench_ids() {
    let mut srv = srv16("raid-ench", 2);
    let c = village(&mut srv);
    let i = add_player(&mut srv, 1.5, c.1 as f64, 1.5);
    crate::potion::add(&mut srv, i, crate::potion::Effect { id: 31, amp: 4, dur: 6000, ambient: false, particles: true });
    let id = raid::create_or_extend(&mut srv, i).unwrap();
    let mut got: Vec<(i16, i16)> = vec![];
    for seed in 0..32i64 {
        let mut m = Mob::new(Kind::M16(super::m16::N16::Pillager), 0.0, 5.0, 0.0, seed);
        raid::with_raids(0, |rs| {
            let r = rs.list.get_mut(&id).unwrap();
            raid::apply_buffs(r, 6, &mut m);
        });
        if let Some(it) = &m.equipment[0] {
            if let Some(tag) = &it.tag {
                got = tag.list("ench").iter().filter_map(|t| t.compound()).map(|c| (c.int("id") as i16, c.int("lvl") as i16)).collect();
                break;
            }
        }
    }
    assert!(got.contains(&(raid::ENCH_QUICK_CHARGE, 2)), "빠른 장전 II (73): {got:?}");
    assert!(got.contains(&(raid::ENCH_MULTISHOT, 1)), "다중 발사 I (72): {got:?}");
}

#[test]
fn potion_nbt_roundtrip_1165_raid_effects() {
    set_current(SrvVer::V1_16_5);
    for (id, amp, dur) in [(31, 4, 120000), (32, 2, 48000)] {
        let eff = crate::potion::Effect { id, amp, dur, ambient: false, particles: false };
        let tag = crate::potion::to_nbt(&eff);
        let got = crate::potion::from_nbt(tag.compound().unwrap()).expect("1.16.5 효과 읽기");
        assert_eq!((got.id, got.amp, got.dur), (id, amp, dur));
    }
    set_current(SrvVer::V1_12_2);
    let tag = crate::potion::to_nbt(&crate::potion::Effect { id: 31, amp: 0, dur: 100, ambient: false, particles: false });
    assert!(crate::potion::from_nbt(tag.compound().unwrap()).is_none(), "1.12.2 는 27 초과 거절");
}

