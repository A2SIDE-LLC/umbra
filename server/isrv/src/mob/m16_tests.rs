//! ---- mob1165 ---- 1.16.5 몹 단위 시험. `cargo test --release --lib m16`

use super::m16::{self, N16, ALL16, LIST};
use super::*;
use crate::mob::{self as mobmod, Kind};
use crate::server::{test_server, Server};
use crate::ver::{set_current, SrvVer};

fn srv16(tag: &str) -> Server {
    set_current(SrvVer::V1_16_5);
    let mut s = test_server(tag, 2);
    s.props.ver = SrvVer::V1_16_5;
    s
}

fn add_player(srv: &mut Server, x: f64, y: f64, z: f64) -> usize {
    let (conn, rx) = crate::conn::Conn::test();
    std::mem::forget(rx);
    let eid = 1 + srv.players.len() as i32;
    let mut p = crate::player::Player::new(eid, format!("p{eid}"), eid as u128, conn);
    p.joined = true;
    p.x = x;
    p.y = y;
    p.z = z;
    p.on_ground = true;
    srv.players.push(p);
    srv.players.len() - 1
}

fn tick(srv: &mut Server) {
    srv.tick += 1;
    mobmod::tick(srv);
}

fn ground(srv: &Server) -> f64 {
    (0..80).rev().find(|&y| srv.world.get(0, y, 0) >> 4 != 0).map(|y| y as f64 + 1.0).unwrap()
}

/// (x0..x1, y0..y1, z0..z1) 를 고인 물(9)로
fn pool(srv: &mut Server, x0: i32, x1: i32, y0: i32, y1: i32, z0: i32, z1: i32) {
    for x in x0..=x1 {
        for y in y0..=y1 {
            for z in z0..=z1 {
                srv.world.set(x, y, z, 9 << 4);
            }
        }
    }
}

#[test]
fn names_only_on_1165() {
    for v in [SrvVer::V1_7_10, SrvVer::V1_8_9, SrvVer::V1_12_2] {
        set_current(v);
        assert_eq!(Kind::from_name("minecraft:cod"), None, "{v:?} 에는 대구 없음");
        assert_eq!(Kind::from_name("drowned"), None);
        assert!(!kinds::all_here().any(|k| matches!(k, Kind::M16(_))));
        assert!(!v.has_entity(N16::Cod.net_id() as i32), "{v:?} 와이어도 막음");
    }
    set_current(SrvVer::V1_16_5);
    assert_eq!(Kind::from_name("minecraft:cod"), Some(Kind::M16(N16::Cod)));
    assert_eq!(Kind::from_name("piglin_brute"), Some(Kind::M16(N16::PiglinBrute)));
    assert_eq!(Kind::from_save_id("minecraft:wandering_trader"), Some(Kind::M16(N16::WanderingTrader)));
    // 1.12 몹도 그대로 찾힘
    assert_eq!(Kind::from_name("Shulker"), Some(Kind::Shulker));
    set_current(SrvVer::V1_8_9);
}

#[test]
fn net_ids_and_registry() {
    set_current(SrvVer::V1_16_5);
    let mut seen = std::collections::HashSet::new();
    for n in LIST {
        assert!(seen.insert(n.net_id()), "{n:?} 번호 겹침");
        assert_eq!(m16::from_net(n.net_id() as i32), Some(n));
        // 1.16.5 등록 번호가 있어야 (data/items1165.json entity_names = 정품 registries entity_type)
        let id16 = crate::v1165::tables::ent16_of12(n.net_id() as i32);
        assert_eq!(id16, crate::v1165::tables::ent16(n.name()), "{n:?}");
        assert!(id16.is_some(), "{n:?} 1.16 등록 없음");
        assert_eq!(crate::datapack::tags::entity_name16(Kind::M16(n)), Some(n.save_id()));
    }
    // 정품 1.16.5 registries entity_type 번호 몇 개 (대조)
    assert_eq!(crate::v1165::tables::ent16_of12(N16::Cod.net_id() as i32), Some(10));
    assert_eq!(crate::v1165::tables::ent16_of12(N16::Dolphin.net_id() as i32), Some(13));
    assert_eq!(crate::v1165::tables::ent16_of12(N16::Drowned.net_id() as i32), Some(16));
    assert_eq!(crate::v1165::tables::ent16_of12(N16::Phantom.net_id() as i32), Some(58));
    assert_eq!(crate::v1165::tables::ent16_of12(N16::Zoglin.net_id() as i32), Some(101));
    // 1.8 번호 길은 그대로
    assert_eq!(crate::v1165::tables::ent16_of12(54), crate::v1165::tables::ent16("zombie"));
    set_current(SrvVer::V1_8_9);
}

#[test]
fn attrs_match_vanilla() {
    // arm DefaultAttributes 대조 (체력, 속도, 공격)
    let a = |n: N16| n.attrs();
    assert_eq!(a(N16::Cod).max_health, 3.0);
    assert_eq!((a(N16::Dolphin).max_health, a(N16::Dolphin).speed as f32, a(N16::Dolphin).attack), (10.0, 1.2, 3.0));
    assert_eq!((a(N16::Turtle).max_health, a(N16::Turtle).speed), (30.0, 0.25));
    assert_eq!((a(N16::Ravager).max_health, a(N16::Ravager).attack, a(N16::Ravager).kb_resist), (100.0, 12.0, 0.75));
    assert_eq!((a(N16::PiglinBrute).max_health, a(N16::PiglinBrute).attack), (50.0, 7.0));
    assert_eq!((a(N16::Hoglin).max_health, a(N16::Hoglin).kb_resist as f32), (40.0, 0.6));
    assert_eq!(N16::Hoglin.size(), (1.3964844, 1.4));
    assert!(N16::Strider.fire_immune() && N16::Zoglin.fire_immune() && !N16::Piglin.fire_immune());
}

/// 서버 안 1.8 꼴 메타 → v1122 → v1165 직렬화기 (정품 1.16.5 defineSynchedData 대조)
fn meta16(m: &Mob) -> Vec<(u8, i32)> {
    let mut o = crate::proto::Out(Vec::new());
    track::write_meta(&mut o, m);
    let v8 = crate::v1122::meta::read_189(&mut crate::proto::Buf::new(&o.0)).unwrap();
    let net = m.kind.net_id();
    let v12 = crate::v1122::meta::convert(crate::v1122::meta::Kind::Mob(net), net as i32, &v8);
    let mut o12 = crate::proto::Out(Vec::new());
    crate::v1122::meta::write_1122(&mut o12, &v12);
    let m12 = crate::v1165::meta::read12(&mut crate::proto::Buf::new(&o12.0)).unwrap();
    let b = crate::v1165::meta::convert(crate::v1165::meta::K16::Mob(net as i32), &m12).unwrap();
    crate::v1165::meta::read16_pub(&b)
}

#[test]
fn meta_serializers_1165() {
    set_current(SrvVer::V1_16_5);
    let has = |v: &[(u8, i32)], i: u8, s: i32| v.iter().any(|&(a, b)| a == i && b == s);
    // 복어: 15 FromBucket bool(7) · 16 PuffState int(1)
    let m = Mob::new(Kind::M16(N16::Pufferfish), 0.0, 4.0, 0.0, 1);
    let v = meta16(&m);
    assert!(has(&v, 15, 7) && has(&v, 16, 1), "{v:?}");
    // 돌고래: 15 보물 BlockPos(9) · 16 GotFish bool · 17 Moistness int
    let v = meta16(&Mob::new(Kind::M16(N16::Dolphin), 0.0, 4.0, 0.0, 1));
    assert!(has(&v, 15, 9) && has(&v, 16, 7) && has(&v, 17, 1), "{v:?}");
    // 판다: 15 아기 bool · 16..18 int · 19..21 byte
    let v = meta16(&Mob::new(Kind::M16(N16::Panda), 0.0, 4.0, 0.0, 1));
    assert!(has(&v, 15, 7) && has(&v, 16, 1) && has(&v, 19, 0) && has(&v, 21, 0), "{v:?}");
    // 팬텀 15 크기 int · 살아있는 것 공통 8 체력 float · Mob 깃발 14 byte (AI 끔 칸)
    let v = meta16(&Mob::new(Kind::M16(N16::Phantom), 0.0, 4.0, 0.0, 1));
    assert!(has(&v, 15, 1) && has(&v, 8, 2) && has(&v, 14, 0), "{v:?}");
    // 피글린: 15·16·17·18 bool
    let v = meta16(&Mob::new(Kind::M16(N16::Piglin), 0.0, 4.0, 0.0, 1));
    assert!((15..=18).all(|i| has(&v, i, 7)), "{v:?}");
    // 정품 대조: 여우 18·19 · 고양이 17 · 상인 라마 17 OptionalUUID(12)
    let v = meta16(&Mob::new(Kind::M16(N16::Fox), 0.0, 4.0, 0.0, 1));
    assert!(has(&v, 18, 12) && has(&v, 19, 12), "{v:?}");
    let v = meta16(&Mob::new(Kind::M16(N16::Cat), 0.0, 4.0, 0.0, 1));
    assert!(has(&v, 17, 12) && has(&v, 18, 1), "{v:?}");
    let v = meta16(&Mob::new(Kind::M16(N16::TraderLlama), 0.0, 4.0, 0.0, 1));
    assert!(has(&v, 17, 12), "{v:?}");
    // 1.16 번호 22 이상이나 서버 안 번호가 새면 안 됨
    for n in LIST {
        let v = meta16(&Mob::new(Kind::M16(n), 0.0, 4.0, 0.0, 1));
        assert!(v.iter().all(|&(i, _)| i <= 21), "{n:?} {v:?}");
    }
    set_current(SrvVer::V1_8_9);
}

#[test]
fn summon_all_1165() {
    let mut s = srv16("m16sum");
    let y = ground(&s);
    for k in ALL16 {
        let eid = mobmod::summon(&mut s, k, 0.5, y, 0.5);
        let m = s.mobs.list.iter().find(|m| m.eid == eid).unwrap_or_else(|| panic!("{k:?} 안 들어감"));
        assert_eq!(m.kind, k);
        assert!(!m.tasks.entries.is_empty(), "{k:?} 작업 없음");
        assert_eq!(m.health, m.attrs.max_health as f32, "{k:?}");
    }
    // 약탈자 쇠뇌 (bdt.a — 쇠뇌가 확장 아이템에 없으면 활)
    let p = s.mobs.list.iter().find(|m| m.kind == Kind::M16(N16::Pillager)).unwrap();
    assert!(p.equipment[0].is_some());
    for _ in 0..40 {
        tick(&mut s);
    }
    set_current(SrvVer::V1_8_9);
}

#[test]
fn fish_swims_and_suffocates_on_land() {
    let mut s = srv16("m16fish");
    let y = ground(&s) as i32;
    // 바닥을 파고 물 (x 0..8, y-3..y+2)
    pool(&mut s, -4, 8, y - 3, y + 2, -4, 4);
    let fish = mobmod::summon(&mut s, Kind::M16(N16::Cod), 2.5, (y - 1) as f64, 0.5);
    let land = mobmod::summon(&mut s, Kind::M16(N16::Salmon), 20.5, y as f64 + 3.0, 20.5);
    // noActionTime(isrv entity_age) 가 100 을 넘으면 헤엄을 안 고른다 — 플레이어 없는 시험이라 붙박이로
    s.mobs.list.iter_mut().find(|m| m.eid == fish).unwrap().persistent = true;
    let start = s.mobs.list.iter().find(|m| m.eid == fish).unwrap().b.pos;
    let mut moved = false;
    for _ in 0..600 {
        tick(&mut s);
        if let Some(m) = s.mobs.list.iter().find(|m| m.eid == fish) {
            moved |= dist_sq(m.b.pos, start) > 1.0;
        }
    }
    let f = s.mobs.list.iter().find(|m| m.eid == fish).expect("물속 대구가 죽음");
    assert!(f.b.in_water, "대구가 물 밖으로 ({:?})", f.b.pos);
    assert_eq!(f.air, 300);
    assert!(moved, "대구가 헤엄치지 않음");
    // 땅의 연어: 숨 300 → −20 마다 2 피해 → 체력 3 이면 죽는다 (bay.a)
    assert!(s.mobs.list.iter().find(|m| m.eid == land).is_none_or(|m| !m.alive() || m.health < 3.0), "땅 연어가 멀쩡함");
    set_current(SrvVer::V1_8_9);
}

#[test]
fn pufferfish_puffs_and_poisons() {
    let mut s = srv16("m16puff");
    let y = ground(&s) as i32;
    pool(&mut s, -4, 4, y - 3, y + 1, -4, 4);
    let i = add_player(&mut s, 0.5, (y - 2) as f64, 0.5);
    let eid = mobmod::summon(&mut s, Kind::M16(N16::Pufferfish), 0.5, (y - 2) as f64, 1.0);
    let mut puff = 0;
    for _ in 0..80 {
        // ---- ai165 ---- 복어가 이제 azw 식으로 헤엄쳐 다님 → 부풂(bap.j)만 보도록 복어를 제자리에 묶어 둠
        if let Some(m) = s.mobs.list.iter_mut().find(|m| m.eid == eid) {
            m.b.set_position(0.5, (y - 2) as f64, 1.0);
            m.b.vel = phys::DVec3::ZERO;
        }
        tick(&mut s);
        let m = s.mobs.list.iter().find(|m| m.eid == eid).unwrap();
        puff = puff.max(m16::st(m).unwrap().puff);
    }
    assert_eq!(puff, 2, "가까이 있으면 2 단계까지 (bap.j: 40 틱 넘으면 2)");
    assert!(crate::potion::has(&s, i, 19), "독(19) 이 안 걸림");
    set_current(SrvVer::V1_8_9);
}

#[test]
fn zombie_becomes_drowned_underwater() {
    let mut s = srv16("m16drown");
    let y = ground(&s) as i32;
    pool(&mut s, -3, 3, y - 4, y + 3, -3, 3);
    let z = mobmod::summon(&mut s, Kind::Zombie, 0.5, (y - 3) as f64, 0.5);
    if let Some(m) = s.mobs.list.iter_mut().find(|m| m.eid == z) {
        m.no_ai = false;
        m.persistent = true;
        m.equipment[4] = Some(crate::proto::Item::new(298, 1, 0));
    }
    let mut drowned = false;
    for _ in 0..1000 {
        // 떠오르지 않게 바닥에 붙여 둠 (정품도 머리까지 잠겨야 셈)
        if let Some(m) = s.mobs.list.iter_mut().find(|m| m.eid == z) {
            m.b.set_position(0.5, (y - 3) as f64, 0.5);
            m.b.vel = phys::DVec3::ZERO;
        }
        tick(&mut s);
        if s.mobs.list.iter().any(|m| m.kind == Kind::M16(N16::Drowned)) {
            drowned = true;
            break;
        }
    }
    assert!(drowned, "600 + 300 틱 안에 드라운드가 안 됨");
    assert!(s.mobs.list.iter().all(|m| m.eid != z), "옛 좀비가 남음");
    set_current(SrvVer::V1_8_9);
}

#[test]
fn zombie_stays_on_1122() {
    set_current(SrvVer::V1_12_2);
    let mut s = test_server("m16z12", 2);
    s.props.ver = SrvVer::V1_12_2;
    let y = ground(&s) as i32;
    pool(&mut s, -3, 3, y - 4, y + 3, -3, 3);
    let z = mobmod::summon(&mut s, Kind::Zombie, 0.5, (y - 3) as f64, 0.5);
    for _ in 0..1000 {
        if let Some(m) = s.mobs.list.iter_mut().find(|m| m.eid == z) {
            m.b.set_position(0.5, (y - 3) as f64, 0.5);
            m.health = 20.0;
        }
        tick(&mut s);
    }
    assert!(s.mobs.list.iter().any(|m| m.eid == z && m.kind == Kind::Zombie), "1.12.2 서버 좀비가 바뀜");
    set_current(SrvVer::V1_8_9);
}

#[test]
fn phantom_targets_and_circles() {
    let mut s = srv16("m16phan");
    let y = ground(&s);
    s.world.time = 18000;
    let i = add_player(&mut s, 0.5, y, 0.5);
    let eid = mobmod::summon(&mut s, Kind::M16(N16::Phantom), 0.5, y + 20.0, 0.5);
    let mut targeted = false;
    let mut flew = 0.0f64;
    let start = s.mobs.list.iter().find(|m| m.eid == eid).unwrap().b.pos;
    for _ in 0..300 {
        tick(&mut s);
        let m = s.mobs.list.iter().find(|m| m.eid == eid).unwrap();
        targeted |= m.attack_target == Some(s.players[i].eid);
        flew = flew.max(dist_sq(m.b.pos, start));
    }
    assert!(targeted, "팬텀이 플레이어를 안 노림");
    assert!(flew > 9.0, "팬텀이 날지 않음");
    set_current(SrvVer::V1_8_9);
}

#[test]
fn nbt_round_trip() {
    set_current(SrvVer::V1_16_5);
    let mut m = Mob::new(Kind::M16(N16::TropicalFish), 0.0, 4.0, 0.0, 9);
    m16::st_mut(&mut m).unwrap().variant = 0x0102_0301;
    let mut p = Mob::new(Kind::M16(N16::Phantom), 0.0, 4.0, 0.0, 9);
    {
        let s = m16::st_mut(&mut p).unwrap();
        s.size = 5;
        s.anchor = (1, 70, -3);
    }
    for m in [m, p] {
        let t = store::write(&m);
        assert_eq!(t.str("id"), m.kind.name());
        let back = store::read(&t, 1).expect("다시 읽기");
        assert_eq!(back.kind, m.kind);
        let (a, b) = (m16::st(&m).unwrap(), m16::st(&back).unwrap());
        assert_eq!((a.variant, a.size, a.anchor), (b.variant, b.size, b.anchor));
    }
    set_current(SrvVer::V1_8_9);
}

#[test]
fn spawn_tables_only_1165() {
    use super::spawn::{list, type_of, Type};
    set_current(SrvVer::V1_12_2);
    assert!(list(0, Type::WaterAmbient).is_empty());
    assert!(!list(0, Type::Monster).iter().any(|e| matches!(e.kind, Some(Kind::M16(_)))));
    set_current(SrvVer::V1_16_5);
    assert!(list(0, Type::WaterAmbient).iter().any(|e| e.kind == Some(Kind::M16(N16::Cod))));
    assert!(list(0, Type::Monster).iter().any(|e| e.kind == Some(Kind::M16(N16::Drowned))));
    assert!(list(16, Type::Creature).iter().any(|e| e.kind == Some(Kind::M16(N16::Turtle))));
    assert_eq!(type_of(Kind::M16(N16::Cod)), Some(Type::WaterAmbient));
    assert_eq!(type_of(Kind::M16(N16::Dolphin)), Some(Type::Water));
    assert_eq!(type_of(Kind::M16(N16::Drowned)), Some(Type::Monster));
    set_current(SrvVer::V1_8_9);
}

/// bde.f + bde.a(aqm, float): 삼지창 든 드라운드가 10 칸 안 플레이어에게 삼지창(S0E 94)을 던지고, 맞으면 8 피해 뒤 떨어진다
#[test]
fn drowned_throws_trident() {
    let mut s = srv16("m16tri");
    let y = ground(&s);
    s.world.time = 18000;
    let i = add_player(&mut s, 6.5, y, 0.5);
    let eid = mobmod::summon(&mut s, Kind::M16(N16::Drowned), 0.5, y, 0.5);
    let tid = crate::flat::item_named("trident").expect("1.16.5 서버에 삼지창 아이템").id as i16;
    if let Some(m) = s.mobs.list.iter_mut().find(|m| m.eid == eid) {
        m.no_ai = false;
        m.persistent = true;
        m.equipment[0] = Some(crate::proto::Item::new(tid, 1, 0));
    }
    let before = crate::bow::count();
    let mut thrown = false;
    let mut hurt = false;
    for _ in 0..200 {
        if let Some(m) = s.mobs.list.iter_mut().find(|m| m.eid == eid) {
            m.b.set_position(0.5, y, 0.5);
        }
        s.players[i].health = s.players[i].health.max(1.0);
        let h0 = s.players[i].health;
        tick(&mut s);
        crate::bow::tick(&mut s);
        thrown |= crate::bow::count() > before;
        if s.players[i].health < h0 {
            hurt = true;
            assert!(h0 - s.players[i].health >= 7.9, "삼지창 피해 {} (8 이어야)", h0 - s.players[i].health);
            break;
        }
    }
    assert!(thrown, "삼지창을 안 던짐");
    assert!(hurt, "삼지창이 안 맞음");
    // 낚싯대(삼지창 아님)면 던지지 않는다
    if let Some(m) = s.mobs.list.iter_mut().find(|m| m.eid == eid) {
        m.equipment[0] = Some(crate::proto::Item::new(346, 1, 0));
    }
    assert!(!m16::ranged_ok(s.mobs.list.iter().find(|m| m.eid == eid).unwrap()));
    set_current(SrvVer::V1_8_9);
}

/// chu PhantomSpawner: 밤·하늘 보이는 63 이상·오래 안 잔 플레이어 위 20~34 칸에 팬텀. 막 잔 플레이어·1.8.9 서버는 없음
#[test]
fn phantom_spawns_for_insomniac() {
    let mut s = srv16("m16phsp");
    // test_server 의 세계는 차원 1 로 만들어진다 — 겉세계로
    s.world.dim = 0;
    s.level.data.set("Difficulty", crate::nbt::Tag::Byte(3));
    s.world.time = 3_000_000;
    s.level.data.set("DayTime", crate::nbt::Tag::Long(18000));
    s.dims.here.weather.sky_sub = 11;
    let y = ground(&s).max(64.0);
    let i = add_player(&mut s, 0.5, y, 0.5);
    // 막 잤으면 (time_since_rest 1) rand(1) < 72000 — 안 나옴
    s.players[i].stats.insert("stat.timeSinceRest".into(), 1);
    for _ in 0..20000 {
        m16::phantom_spawner(&mut s, true);
    }
    assert!(!s.mobs.list.iter().any(|m| m.kind == Kind::M16(N16::Phantom)), "잔 플레이어에게 팬텀");
    s.players[i].stats.insert("stat.timeSinceRest".into(), i32::MAX);
    let mut n = 0;
    for _ in 0..20000 {
        n += m16::phantom_spawner(&mut s, true);
    }
    assert!(n > 0, "오래 안 잤는데 팬텀이 안 나옴");
    let m = s.mobs.list.iter().find(|m| m.kind == Kind::M16(N16::Phantom)).unwrap();
    assert!(m.b.pos.y >= y.floor() + 20.0 && m.b.pos.y < y.floor() + 35.0, "높이 {}", m.b.pos.y);
    // 적 생성 꺼짐이면 없음
    assert_eq!(m16::phantom_spawner(&mut s, false), 0);
    set_current(SrvVer::V1_8_9);
    s.mobs.list.clear();
    let mut n = 0;
    for _ in 0..20000 {
        n += m16::phantom_spawner(&mut s, true);
    }
    assert_eq!(n, 0, "1.8.9 서버에 팬텀");
}

/// bet.a(bes, bfw, aot): 금괴를 주면 120 틱 감상 뒤 물물교환 (jar 가 있으면 표대로 던짐 — 없으면 아무것도). 아기·금괴 아님은 거절
#[test]
fn piglin_takes_gold_and_admires() {
    let mut s = srv16("m16barter");
    let y = ground(&s);
    let i = add_player(&mut s, 2.5, y, 0.5);
    let eid = mobmod::summon(&mut s, Kind::M16(N16::Piglin), 0.5, y, 0.5);
    if let Some(m) = s.mobs.list.iter_mut().find(|m| m.eid == eid) {
        m.persistent = true;
        if let Some(st) = m16::st_mut(m) {
            st.baby = false;
            st.immune = true;
        }
    }
    let held = s.players[i].inv.held;
    s.players[i].inv.main[held] = Some(crate::proto::Item::new(264, 1, 0));
    assert!(!m16::interact(&mut s, i, eid), "다이아몬드를 받음");
    s.players[i].inv.main[held] = Some(crate::proto::Item::new(266, 3, 0));
    assert!(m16::interact(&mut s, i, eid), "금괴를 안 받음");
    assert_eq!(s.players[i].inv.main[held].as_ref().map(|x| x.count), Some(2), "금괴 하나만 떼야");
    assert!(!m16::interact(&mut s, i, eid), "감상 중에 또 받음");
    let admire = |s: &Server| s.mobs.list.iter().find(|m| m.eid == eid).and_then(m16::st).map(|x| x.admire).unwrap_or(-1);
    assert_eq!(admire(&s), 120);
    for _ in 0..121 {
        tick(&mut s);
    }
    assert_eq!(admire(&s), 0, "120 틱 뒤 감상 끝");
    assert!(m16::interact(&mut s, i, eid), "끝난 뒤 다시 받아야");
    set_current(SrvVer::V1_8_9);
}

/// ---- sp1165b ---- bab.b(bfw, aot): 안 길든 고양이에게 대구 → 1/3 길듦(주인·앉으라·상태 7), 열대어는 안 받음.
/// 길든 뒤 주인이 빈손으로 쓰기 → 앉으라 명령 뒤집기, 메타 16 깃발(1 앉음 · 4 길듦)·17 주인 글
#[test]
fn cat_tames_with_cod_and_sits() {
    let mut s = srv16("sp1165b-cat");
    let y = ground(&s);
    let i = add_player(&mut s, 1.5, y, 0.5);
    let eid = mobmod::summon(&mut s, Kind::M16(N16::Cat), 0.5, y, 0.5);
    let held = s.players[i].inv.held;
    let puuid = s.players[i].uuid;
    // 열대어(349:2)는 고양이 먹이 아님 — 받지 않고 줄지도 않음 (다만 living 번식으로 새지 않게 true)
    s.players[i].inv.main[held] = Some(crate::proto::Item::new(349, 5, 2));
    let _ = m16::interact(&mut s, i, eid);
    assert_eq!(s.players[i].inv.main[held].as_ref().map(|x| x.count), Some(5), "열대어를 먹음");
    let tamed = |s: &Server| s.mobs.list.iter().find(|m| m.eid == eid).is_some_and(|m| matches!(&m.x, mobmod::Extra::Animal(a) if a.tamed));
    s.players[i].inv.main[held] = Some(crate::proto::Item::new(349, 64, 0));
    let mut tries = 0;
    while !tamed(&s) && tries < 60 {
        assert!(m16::interact(&mut s, i, eid));
        tries += 1;
    }
    assert!(tamed(&s), "대구 60 개로 안 길듦");
    assert_eq!(s.players[i].inv.main[held].as_ref().map(|x| x.count), Some(64 - tries), "하나씩 줄어야");
    let m = s.mobs.list.iter().find(|m| m.eid == eid).unwrap();
    assert!(matches!(&m.x, mobmod::Extra::Animal(a) if a.owner == Some(puuid)));
    assert!(m16::st(m).unwrap().sit_order, "길들면 앉으라 명령");
    // 앉기 goal 이 돌면 메타 앉음 깃발
    for _ in 0..5 {
        tick(&mut s);
    }
    let m = s.mobs.list.iter().find(|m| m.eid == eid).unwrap();
    let mut o = crate::proto::Out::id(0);
    m16::write_meta(&mut o, m);
    let b = o.0.clone();
    // 깃발 칸 = 16 + 8 = 24 (byte 0 꼴) 뒤 값
    let k = b.iter().position(|&x| x == 24).expect("메타 24 없음");
    assert_eq!(b[k + 1] as i8 & 5, 5, "앉음·길듦 깃발");
    assert!(b.windows(2).any(|w| w == [(4 << 5) | 25, 36]), "주인 UUID 글(36자) 없음");
    // 주인이 빈손으로 → 일어남 (명령 끔)
    s.players[i].inv.main[held] = None;
    assert!(m16::interact(&mut s, i, eid));
    assert!(!m16::st(s.mobs.list.iter().find(|m| m.eid == eid).unwrap()).unwrap().sit_order);
    for _ in 0..3 {
        tick(&mut s);
    }
    let m = s.mobs.list.iter().find(|m| m.eid == eid).unwrap();
    assert!(matches!(&m.x, mobmod::Extra::Animal(a) if !a.sitting), "명령 끈 뒤에도 앉아 있음");
    // 1.16 청금석(1.8 351:4)은 DyeItem 이 아님 → 목걸이 그대로
    let (lid, lmeta) = crate::v1165::tables::item12_named("lapis_lazuli").unwrap();
    s.players[i].inv.main[held] = Some(crate::proto::Item::new(lid, 2, lmeta));
    m16::interact(&mut s, i, eid);
    assert_eq!(m16::st(s.mobs.list.iter().find(|m| m.eid == eid).unwrap()).unwrap().collar, None);
    // 목걸이: 주인이 1.16 파랑 염료(blue_dye → DyeColor 파랑 11)
    let (bid, bmeta) = crate::v1165::tables::item12_named("blue_dye").unwrap();
    s.players[i].inv.main[held] = Some(crate::proto::Item::new(bid, 2, bmeta));
    assert!(m16::interact(&mut s, i, eid));
    assert_eq!(m16::st(s.mobs.list.iter().find(|m| m.eid == eid).unwrap()).unwrap().collar, Some(11));
    // 저장·읽기: Owner int×4 · Sitting
    let m = s.mobs.list.iter().find(|m| m.eid == eid).unwrap();
    let mut t = crate::nbt::Compound::new();
    m16::write_nbt(m, &mut t);
    assert!(matches!(t.get("Owner"), Some(crate::nbt::Tag::Ints(v)) if v.len() == 4));
    let mut m2 = crate::mob::Mob::new(Kind::M16(N16::Cat), 0.5, y, 0.5, 7);
    m16::read_nbt(&t, &mut m2);
    assert!(matches!(&m2.x, mobmod::Extra::Animal(a) if a.tamed && a.owner == Some(puuid)));
    assert_eq!(m16::st(&m2).unwrap().collar, Some(11));
    set_current(SrvVer::V1_8_9);
}

/// ---- sp1165b ---- baf.b(bfw, aot): 돌고래에게 fishes 태그 아이템 → GotFish · 하나 줄임 / 다른 아이템은 PASS
#[test]
fn dolphin_takes_fish() {
    let mut s = srv16("sp1165b-dolphin");
    let y = ground(&s);
    let i = add_player(&mut s, 1.5, y, 0.5);
    let eid = mobmod::summon(&mut s, Kind::M16(N16::Dolphin), 0.5, y, 0.5);
    let held = s.players[i].inv.held;
    s.players[i].inv.main[held] = Some(crate::proto::Item::new(264, 1, 0));
    assert!(!m16::interact(&mut s, i, eid), "다이아몬드를 받음");
    s.players[i].inv.main[held] = Some(crate::proto::Item::new(350, 3, 1));
    assert!(m16::interact(&mut s, i, eid), "익힌 연어를 안 받음");
    assert_eq!(s.players[i].inv.main[held].as_ref().map(|x| x.count), Some(2));
    let m = s.mobs.list.iter().find(|m| m.eid == eid).unwrap();
    assert!(m16::st(m).unwrap().got_fish);
    set_current(SrvVer::V1_8_9);
}

/// ---- sp1165b ---- 판다 메타 16·17·18 = UNHAPPY·SNEEZE·EAT 셈 (bal bp·bq·br) — 재채기 중이면 17 이 틱마다 늘어남
#[test]
fn panda_sneeze_counter_meta() {
    let mut m = crate::mob::Mob::new(Kind::M16(N16::Panda), 0.5, 5.0, 0.5, 3);
    if let Some(s) = m16::st_mut(&mut m) {
        s.panda_sneeze = 7;
        s.panda_unhappy = 3;
        s.panda_eat = 2;
    }
    let mut o = crate::proto::Out::id(0);
    m16::write_meta(&mut o, &m);
    let b = o.0.clone();
    let int_at = |slot: u8| {
        let k = b.iter().position(|&x| x == (2 << 5) | (slot + 8)).unwrap();
        i32::from_be_bytes([b[k + 1], b[k + 2], b[k + 3], b[k + 4]])
    };
    assert_eq!((int_at(16), int_at(17), int_at(18)), (3, 7, 2));
}

/// ---- sp1165b ---- 판다 bal.b(bcv) 줍기 → bal.k 앉기 → bal.fl 먹기 틱(메타 18 br) → 다 먹으면 손 비움
#[test]
fn panda_picks_cake_sits_and_eats() {
    let mut s = srv16("sp1165b-panda-eat");
    let y = ground(&s);
    let eid = mobmod::summon(&mut s, Kind::M16(N16::Panda), 0.5, y, 0.5);
    crate::entity::spawn_item_delay(&mut s, 1.0, y, 0.5, crate::proto::Item::new(354, 1, 0), 0);
    let (mut held, mut ate, mut emptied) = (false, false, false);
    for _ in 0..20000 {
        // 시험 서버는 아이템 엔티티를 틱하지 않음 → 땅 위 · 줍기 지연 0 으로 (떨군 케이크를 다시 줍게)
        for e in s.entities.iter_mut() {
            e.on_ground = true;
            if let crate::entity::Kind::Item { pickup_delay, .. } = &mut e.kind {
                *pickup_delay = 0;
            }
        }
        tick(&mut s);
        let m = s.mobs.list.iter().find(|m| m.eid == eid).unwrap();
        let h = m.equipment[0].as_ref().is_some_and(|i| i.id == 354);
        held |= h;
        ate |= m16::st(m).is_some_and(|st| st.panda_eat > 0);
        let cake_left = s.entities.iter().any(|e| !e.removed && matches!(&e.kind, crate::entity::Kind::Item { item, .. } if item.id == 354));
        if held && ate && !h && !cake_left {
            emptied = true;
            break;
        }
    }
    assert!(held, "케이크를 안 주움");
    assert!(ate, "먹기 틱이 안 켜짐");
    assert!(emptied, "다 먹고 손을 안 비움 (케이크가 손이나 땅에 남음)");
    set_current(SrvVer::V1_8_9);
}

/// ---- sp1165b ---- 여우 bah.b(bcv) 입에 하나(나머지는 그 자리 새 아이템) → bah.k 600 틱 넘으면 먹어 없앰
#[test]
fn fox_takes_one_in_mouth_and_eats() {
    let mut s = srv16("sp1165b-fox-mouth");
    let y = ground(&s);
    let eid = mobmod::summon(&mut s, Kind::M16(N16::Fox), 0.5, y, 0.5);
    if let Some(m) = s.mobs.list.iter_mut().find(|m| m.eid == eid) {
        m.equipment[0] = None;
    }
    crate::entity::spawn_item_delay(&mut s, 1.0, y, 0.5, crate::proto::Item::new(297, 3, 0), 0);
    let (mut took, mut ate) = (false, false);
    for _ in 0..3000 {
        tick(&mut s);
        let m = s.mobs.list.iter().find(|m| m.eid == eid).unwrap();
        let bread = m.equipment[0].as_ref().filter(|i| i.id == 297).map(|i| i.count);
        if !took && bread == Some(1) {
            took = true;
            let left: i32 = s.entities.iter().filter(|e| !e.removed).filter_map(|e| match &e.kind {
                crate::entity::Kind::Item { item, .. } if item.id == 297 => Some(item.count as i32),
                _ => None,
            }).sum();
            assert_eq!(left, 2, "나머지 2 개가 땅에 없음");
        }
        if took && bread.is_none() && m.equipment[0].is_none() {
            ate = true;
            break;
        }
        // 떨어진 나머지를 다시 줍지 않게 (시험 서버는 아이템을 틱하지 않음 — 줍기 지연 0 그대로)
        if took {
            for e in s.entities.iter_mut() {
                if let crate::entity::Kind::Item { pickup_delay, .. } = &mut e.kind {
                    *pickup_delay = 100;
                }
            }
        }
    }
    assert!(took, "빵을 입에 안 묾");
    assert!(ate, "600 틱 넘어도 안 먹음");
    set_current(SrvVer::V1_8_9);
}

/// ---- sp1165b ---- 판다 bal.fr 재채기: 10 안 어른·땅 위·한가 판다(자기 포함)가 dK 로 뜀
#[test]
fn panda_sneeze_makes_nearby_pandas_jump() {
    let mut s = srv16("sp1165b-panda-sneeze");
    let y = ground(&s);
    let a = mobmod::summon(&mut s, Kind::M16(N16::Panda), 0.5, y, 0.5);
    let b = mobmod::summon(&mut s, Kind::M16(N16::Panda), 4.5, y, 0.5);
    let far = mobmod::summon(&mut s, Kind::M16(N16::Panda), 30.5, y, 0.5);
    for _ in 0..20 {
        tick(&mut s);
    }
    for m in s.mobs.list.iter_mut() {
        m.set_age(0);
        let is_a = m.eid == a;
        if let Some(st) = m16::st_mut(m) {
            st.flags = if is_a { 2 } else { 0 };
            st.panda_sneeze = if is_a { 20 } else { 0 };
            st.panda_eat = 0;
        }
    }
    let ys = |s: &crate::server::Server| [a, b, far].map(|e| s.mobs.list.iter().find(|m| m.eid == e).unwrap().b.pos.y);
    let y0 = ys(&s);
    let mut top = y0;
    for _ in 0..4 {
        tick(&mut s);
        let y1 = ys(&s);
        for i in 0..3 {
            top[i] = top[i].max(y1[i]);
        }
    }
    assert!(top[0] > y0[0] + 0.2, "재채기한 판다가 안 뜀 {top:?} {y0:?}");
    assert!(top[1] > y0[1] + 0.2, "곁 판다가 안 뜀 {top:?} {y0:?}");
    assert!(top[2] < y0[2] + 0.1, "먼 판다가 뜀 {top:?} {y0:?}");
    set_current(SrvVer::V1_8_9);
}

/// ---- sp1165b ---- 여우 bah.p 찾기 goal(11): 3 칸 떨어진 아이템으로 걸어가 줍는다 (정품 봇 장면과 같은 배치)
#[test]
fn fox_walks_to_item_three_blocks_away() {
    let mut s = srv16("sp1165b-fox-seek");
    let y = ground(&s);
    let eid = mobmod::summon(&mut s, Kind::M16(N16::Fox), 0.5, y, 0.5);
    if let Some(m) = s.mobs.list.iter_mut().find(|m| m.eid == eid) {
        m.equipment[0] = None;
    }
    crate::entity::spawn_item_delay(&mut s, 3.5, y, 0.5, crate::proto::Item::new(297, 3, 0), 0);
    let mut took = false;
    for i in 0..1200 {
        for e in s.entities.iter_mut() {
            e.on_ground = true;
        }
        tick(&mut s);
        let m = s.mobs.list.iter().find(|m| m.eid == eid).unwrap();
        if i % 100 == 0 {
            eprintln!("t{i} pos {:.2},{:.2},{:.2} tasks {:?} nav {:?}", m.b.pos.x, m.b.pos.y, m.b.pos.z, m.tasks.exec.iter().map(|&k| format!("{}:{:?}", m.tasks.entries[k].pri, m.tasks.entries[k].task)).collect::<Vec<_>>(), m.nav.path.is_some());
        }
        if m.equipment[0].as_ref().is_some_and(|i| i.id == 297) {
            took = true;
            break;
        }
    }
    assert!(took, "3 칸 떨어진 빵을 안 주움");
    set_current(SrvVer::V1_8_9);
}

/// ---- sp1165b ---- 1.16 /summon: 불러오기 경로라 공기 0 에서 시작, 물 밖에서 틱마다 +4 (aqm.baseTick increaseAirSupply)
#[test]
fn summoned_mob_air_ramps_by_four() {
    let mut s = srv16("sp1165b-air");
    let y = ground(&s);
    let eid = crate::mob::summon_cmd16(&mut s, Kind::M16(N16::Fox), 0.5, y, 0.5);
    let air = |s: &crate::server::Server| s.mobs.list.iter().find(|m| m.eid == eid).unwrap().air;
    assert_eq!(air(&s), 0);
    tick(&mut s);
    assert_eq!(air(&s), 4);
    tick(&mut s);
    assert_eq!(air(&s), 8);
    for _ in 0..100 {
        tick(&mut s);
    }
    assert_eq!(air(&s), 300);
    set_current(SrvVer::V1_8_9);
}
