//! ---- fix12s-core ---- 1.9 이후 서버: 1.12 마법 표·목록(정품 jar 결과와 대조)·수선·서리 걷기
use crate::jrand::JRandom;
use crate::proto::Item;

/// alm.b(Random, aip, int, boolean) — tools/dump/EnchList1122.java 로 정품 jar 에서 뽑은 216 줄과 같아야 한다
#[test]
fn build_list12_matches_vanilla() {
    crate::ver::set_current(crate::ver::SrvVer::V1_12_2);
    let want = include_str!("../../../../data/physref1122/enchlist1122.txt");
    let mut n = 0;
    for line in want.lines().filter(|l| !l.starts_with('#') && !l.is_empty()) {
        let f: Vec<&str> = line.splitn(5, ' ').collect();
        let (id, lv, seed, tr) = (f[0].parse::<i16>().unwrap(), f[1].parse::<i32>().unwrap(), f[2].parse::<i64>().unwrap(), f[3] == "1");
        let got = crate::enchant::build_list12(&mut JRandom::new(seed), &Item::new(id, 1, 0), lv, tr);
        let got: Vec<String> = got.iter().map(|(e, l)| format!("{e}:{l}")).collect();
        assert_eq!(got.join(","), f.get(4).copied().unwrap_or(""), "{line}");
        n += 1;
    }
    assert_eq!(n, 216);
    crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
}

#[test]
fn tables_switch_by_version() {
    crate::ver::set_current(crate::ver::SrvVer::V1_12_2);
    for id in [9, 10, 22, 70, 71] {
        assert!(crate::enchant::ench(id).is_some(), "1.12 마법 {id}");
    }
    crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
    for id in [9, 10, 22, 70, 71] {
        assert!(crate::enchant::ench(id).is_none(), "1.8.9 엔 없음 {id}");
    }
}

/// vm.d(aed) 1.12: 손상 × 1 = 값 × 2 까지 고치고 남은 값 = 값 − 고친 양/2
#[test]
fn mending_repairs_then_leftover_xp() {
    crate::ver::set_current(crate::ver::SrvVer::V1_12_2);
    let mut s = crate::randtick::tests::overworld("v12-mending");
    s.props.ver = crate::ver::SrvVer::V1_12_2;
    let _rx = crate::randtick::tests::add_player(&mut s, 8.5, 4.0, 8.5);
    let mut chest = Item::new(311, 1, 100);
    crate::enchant::add(&mut chest, crate::enchant::MENDING, 1);
    s.players[0].inv.armor[2] = Some(chest);
    assert_eq!(crate::xp::mending(&mut s, 0, 10), 0, "20 고치고 남는 것 없음");
    assert_eq!(s.players[0].inv.armor[2].as_ref().unwrap().damage, 80);
    s.players[0].inv.armor[2].as_mut().unwrap().damage = 3;
    assert_eq!(crate::xp::mending(&mut s, 0, 7), 6, "3 고침 → 7 − 3/2 = 6");
    assert_eq!(s.players[0].inv.armor[2].as_ref().unwrap().damage, 0);
    assert_eq!(crate::xp::mending(&mut s, 0, 5), 5, "다 고친 뒤엔 그대로 경험치");
    crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
}

/// alr.a(vp, amu, et, int) freezeNearby: 반지름 min(16, 2 + 레벨), 발 아래 층 고인 물 → 서리 얼음(212)
#[test]
fn frost_walker_freezes_still_water() {
    crate::ver::set_current(crate::ver::SrvVer::V1_12_2);
    let mut s = crate::randtick::tests::overworld("v12-frost");
    s.props.ver = crate::ver::SrvVer::V1_12_2;
    let _rx = crate::randtick::tests::add_player(&mut s, 8.5, 4.0, 8.5);
    s.players[0].on_ground = true;
    for x in 0..16 {
        for z in 0..16 {
            s.world.set(x, 3, z, 9 << 4);
        }
    }
    s.world.set(9, 3, 8, (8 << 4) | 3); // 흐르는 물은 안 얼림
    crate::v1122::block_tick::frost_walk(&mut s, 0, 1);
    assert_eq!(s.world.get(10, 3, 8) >> 4, 212, "반지름 3 안");
    assert_eq!(s.world.get(9, 3, 8), (8 << 4) | 3, "흐르는 물 그대로");
    assert_eq!(s.world.get(13, 3, 8) >> 4, 9, "반지름 3 밖");
    crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
}

/// amu.t() 1.12: doWeatherCycle false 면 비·천둥 시계가 멈춘다 (세기는 그대로 걸음). 1.8.9 서버는 규칙을 안 본다
#[test]
fn do_weather_cycle_rule_stops_clocks() {
    for (ver, stops) in [(crate::ver::SrvVer::V1_12_2, true), (crate::ver::SrvVer::V1_8_9, false)] {
        crate::ver::set_current(ver);
        let mut s = crate::randtick::tests::overworld(&format!("v12-wcycle-{}", ver.name()));
        s.props.ver = ver;
        s.level.set_rule("doWeatherCycle", "false");
        s.level.data.set("rainTime", crate::nbt::Tag::Int(5));
        s.level.data.set("thunderTime", crate::nbt::Tag::Int(5));
        for _ in 0..10 {
            crate::weather::tick(&mut s);
        }
        let rain = s.level.data.int("rainTime");
        if stops {
            assert_eq!(rain, 5, "시계 멈춤");
            assert!(!s.level.data.boolean("raining"));
        } else {
            assert_ne!(rain, 5, "1.8.9 는 그대로 돈다");
            assert!(s.level.data.boolean("raining"), "5 틱 뒤 비 켜짐");
        }
    }
    crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
}

/// agb.a(tv) 1.12 미리보기: 레벨 g·힌트 id h·힌트 레벨 i 가 정품 jar 로 돌린 105 경우와 같다 (data/physref1122/enchpreview1122.txt)
#[test]
fn preview12_matches_vanilla() {
    crate::ver::set_current(crate::ver::SrvVer::V1_12_2);
    let want = include_str!("../../../../data/physref1122/enchpreview1122.txt");
    let mut n = 0;
    for line in want.lines().filter(|l| !l.starts_with('#') && !l.is_empty()) {
        let v: Vec<i64> = line.split(' ').map(|x| x.parse().unwrap()).collect();
        let (id, seed, shelves) = (v[0] as i16, v[1] as i32, v[2] as i32);
        let it = Item::new(id, 1, 0);
        let mut r = JRandom::new(seed as i64);
        let (mut g, mut h, mut lv) = ([0i32; 3], [-1i32; 3], [-1i32; 3]);
        for k in 0..3 {
            g[k] = crate::enchant::table_level(&mut r, k as i32, shelves, &it);
            if g[k] < k as i32 + 1 {
                g[k] = 0;
            }
        }
        for k in 0..3 {
            if g[k] > 0 {
                if let Some(l) = crate::container::enchant::list_for(&mut r, seed, &it, k as i32, g[k]) {
                    if !l.is_empty() {
                        let c = l[r.next_int_n(l.len() as i32) as usize];
                        h[k] = c.0 as i32;
                        lv[k] = c.1;
                    }
                }
            }
        }
        let got: Vec<i64> = [g, h, lv].concat().into_iter().map(|x| x as i64).collect();
        assert_eq!(got, v[3..].to_vec(), "{line}");
        n += 1;
    }
    assert_eq!(n, 105);
    crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
}
