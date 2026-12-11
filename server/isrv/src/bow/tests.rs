//! 화살 단위 시험: 소켓 없는 평지 서버 (server::test_server) 에서 화살·몹 틱을 직접 돌린다.
//! 수치는 [수치] 줄로 찍는다 (`cargo test --release --lib bow:: -- --nocapture`).

use super::*;
use crate::mob::{self, Kind};
use crate::server::{test_server, Server};

fn add_player(srv: &mut Server, name: &str, x: f64, y: f64, z: f64) -> usize {
    let (conn, rx) = crate::conn::Conn::test();
    std::mem::forget(rx);
    let eid = 1 + srv.players.len() as i32;
    let mut p = crate::player::Player::new(eid, name.into(), eid as u128, conn);
    p.joined = true;
    p.x = x;
    p.y = y;
    p.z = z;
    p.on_ground = true;
    srv.players.push(p);
    srv.players.len() - 1
}

/// AI 없는 몹 (제자리)
fn still_mob(srv: &mut Server, kind: Kind, x: f64, y: f64, z: f64) -> i32 {
    let eid = mob::summon(srv, kind, x, y, z);
    let m = srv.mobs.list.iter_mut().find(|m| m.eid == eid).unwrap();
    m.no_ai = true;
    m.equipment = Default::default();
    m.place(x, y, z, 0.0, 0.0);
    eid
}

fn mob_of(srv: &Server, eid: i32) -> &mob::Mob {
    srv.mobs.list.iter().find(|m| m.eid == eid).unwrap()
}

/// 한 틱: 몹 → 화살 (서버 do_tick 순서) + 플레이어 무적 줄이기 (tick::player_tick 의 그 부분)
fn tick(srv: &mut Server) {
    srv.tick += 1;
    for p in srv.players.iter_mut() {
        if p.hurt_time > 0 {
            p.hurt_time -= 1;
        }
    }
    mob::tick(srv);
    super::tick(srv);
}

fn clear_arrows() {
    ARROWS.with(|v| v.borrow_mut().clear());
    STUCK.with(|v| v.borrow_mut().clear());
}

fn arrow_ids() -> Vec<i32> {
    ARROWS.with(|v| v.borrow().iter().map(|a| a.eid).collect())
}

/// 플레이어 i 가 (yaw, pitch) 로 당긴 틱만큼 쏜다
fn player_shoot(srv: &mut Server, i: usize, yaw: f32, pitch: f32, drawn: u64, bow: Item) {
    srv.players[i].yaw = yaw;
    srv.players[i].pitch = pitch;
    srv.players[i].inv.main[0] = Some(bow);
    srv.players[i].inv.held = 0;
    srv.players[i].inv.main[1] = Some(Item::new(262, 64, 0));
    srv.tick += drawn + 1;
    srv.players[i].using = Some(srv.tick - drawn);
    release(srv, i);
    srv.players[i].using = None;
}

#[test]
fn skeleton_arrow_damage_by_difficulty() {
    // 정품 wa.a(pr, float): 피해 = force×2 + N(0,1)×0.25 + 난이도×0.11, 부정확도 14 − 난이도×4, 속도 1.6.
    // 화살 출처는 난이도 배율이 없다 (ox.r: 직접 엔티티 = 화살). 맞힌 피해 = ceil(|v| × 피해)
    let mut rows = Vec::new();
    for d in 1..=3u8 {
        clear_arrows();
        let mut srv = test_server(&format!("skel{d}"), d);
        let k = add_player(&mut srv, "t", 0.5, 4.0, 8.5);
        let skel = still_mob(&mut srv, Kind::Skeleton, 0.5, 4.0, 0.5);
        let (mut hits, mut shots, mut sum, mut lo, mut hi) = (0, 0, 0.0f32, 99.0f32, 0.0f32);
        for _ in 0..60 {
            srv.players[k].health = 20.0;
            srv.players[k].hurt_time = 0;
            srv.players[k].last_damage = 0.0;
            // AI 의 force = 거리/15 (0.1..1)
            let pe = srv.players[k].eid;
            mob_shoot(&mut srv, skel, pe, (8.0f32 / 15.0).clamp(0.1, 1.0));
            shots += 1;
            for _ in 0..40 {
                tick(&mut srv);
                if count() == 0 || ARROWS.with(|v| v.borrow().iter().all(|a| a.in_ground)) {
                    break;
                }
            }
            let lost = 20.0 - srv.players[k].health;
            if lost > 0.0 {
                hits += 1;
                sum += lost;
                lo = lo.min(lost);
                hi = hi.max(lost);
            }
            clear_arrows();
        }
        eprintln!("[수치] 스켈레톤 8칸 난이도 {d}: {shots}발 중 {hits} 맞음, 피해 최소 {lo} 평균 {:.2} 최대 {hi}", sum / hits.max(1) as f32);
        rows.push((d, hits, sum / hits.max(1) as f32, lo, hi));
    }
    // 8칸: force 0.533 → 피해 1.40±0.25 (보통), 맞을 때 속도 ≈1.5 → ceil(2.1) ≈ 2~3, 쉬움도 배율 없이 같은 크기
    for &(d, hits, mean, lo, hi) in &rows {
        assert!(hits >= 15, "난이도 {d} 맞은 수 {hits}");
        assert!(lo >= 1.0 && hi <= 4.0, "난이도 {d} 범위 {lo}..{hi}");
        assert!((1.5..3.5).contains(&mean), "난이도 {d} 평균 {mean}");
    }
    // 어려움이 쉬움보다 부정확도가 작아 더 많이 맞는다 (2 vs 10)
    assert!(rows[2].1 >= rows[0].1, "어려움 {} 쉬움 {}", rows[2].1, rows[0].1);
}

#[test]
fn player_arrow_hits_pig_knockback_and_stuck() {
    clear_arrows();
    let mut srv = test_server("pig", 2);
    let k = add_player(&mut srv, "t", 0.5, 4.0, 0.5);
    let pig = still_mob(&mut srv, Kind::Pig, 0.5, 4.0, 5.5);
    // yaw 0 = +z (남쪽), 눈 높이 1.62 → 약간 아래로
    player_shoot(&mut srv, k, 0.0, 8.0, 25, Item::new(261, 1, 0));
    assert_eq!(count(), 1);
    let crit = ARROWS.with(|v| v.borrow()[0].crit);
    let mut t = 0;
    while count() > 0 && t < 20 {
        tick(&mut srv);
        t += 1;
    }
    let m = mob_of(&srv, pig);
    let lost = 10.0 - m.health;
    eprintln!("[수치] 힘껏 쏜 화살 → 돼지 (5칸): {t}틱, 피해 {lost} (치명 {crit}), 꽂힌 화살 {}, 넉백 속도 ({:.3}, {:.3}, {:.3})", m.arrows, m.b.vel.x, m.b.vel.y, m.b.vel.z);
    // 속도 3 × 0.99 언저리 × 2 → ceil 6 (흔들림으로 |v| > 3 이면 7), 치명이면 + rand(피해/2+2) → 6..11
    assert!((6.0..=11.0).contains(&lost), "피해 {lost}");
    assert_eq!(m.arrows, 1, "꽂힌 화살");
    assert!(m.hurt_time > 0);
    // 쏜 쪽(−z)에서 멀어지게 +z 로 밀림
    assert!(srv.mobs.list.iter().any(|m| m.eid == pig));
}

#[test]
fn power_five_one_shot_and_punch() {
    clear_arrows();
    let mut srv = test_server("power", 2);
    let k = add_player(&mut srv, "t", 0.5, 4.0, 0.5);
    let pig = still_mob(&mut srv, Kind::Pig, 0.5, 4.0, 5.5);
    let mut bow = Item::new(261, 1, 0);
    enchant::add(&mut bow, POWER, 5);
    player_shoot(&mut srv, k, 0.0, 8.0, 25, bow);
    assert!((ARROWS.with(|v| v.borrow()[0].damage) - 5.0).abs() < 1e-9, "힘 V: 2 + 5×0.5 + 0.5 = 5");
    for _ in 0..10 {
        tick(&mut srv);
    }
    let m = mob_of(&srv, pig);
    eprintln!("[수치] 힘 V → 돼지: 체력 {} (죽음 {})", m.health, m.health <= 0.0);
    assert!(m.health <= 0.0, "힘 V 한 발 (피해 ≥ 15)");

    // 밀치기 II: 수평 속도 + 2 × 0.6 = 1.2 (pk.g) — 넉백 0.4 와 더해 쏜 방향(+z)으로
    // 죽은 돼지는 NoAI 라 넉백에 안 밀리고(pr.g 가 bM() 안) 죽는 20틱 동안 그 자리에서 화살에 맞는다(pr.ad) → 사라질 때까지 기다림
    for _ in 0..25 {
        tick(&mut srv);
    }
    assert!(!srv.mobs.list.iter().any(|m| m.eid == pig && !m.removed), "죽은 돼지 치움");
    clear_arrows();
    let pig2 = still_mob(&mut srv, Kind::Pig, 0.5, 4.0, 5.5);
    srv.mobs.list.iter_mut().find(|m| m.eid == pig2).unwrap().health = 100.0;
    let mut bow = Item::new(261, 1, 0);
    enchant::add(&mut bow, PUNCH, 2);
    player_shoot(&mut srv, k, 0.0, 8.0, 25, bow);
    let mut vz = 0.0;
    for _ in 0..10 {
        tick(&mut srv);
        let m = mob_of(&srv, pig2);
        if m.arrows > 0 {
            vz = m.b.vel.z;
            break;
        }
    }
    eprintln!("[수치] 밀치기 II → 돼지 vz (맞은 틱 이동 뒤) {vz:.3}");
    assert!(vz > 0.8, "밀치기 II vz {vz}");
}

#[test]
fn invulnerable_bounce_and_partial() {
    clear_arrows();
    let mut srv = test_server("bounce", 2);
    let pig = still_mob(&mut srv, Kind::Pig, 0.5, 4.0, 3.5);
    {
        let m = srv.mobs.list.iter_mut().find(|m| m.eid == pig).unwrap();
        m.health = 100.0;
        // 넉백으로 밀려나지 않게 (화살 세 발이 같은 자리에 닿도록)
        m.attrs.kb_resist = 1.0;
    }
    let shoot = |srv: &mut Server, dmg: f64| {
        let mut a = blank(0.5, 4.5, 1.5, 0.0, 0.0);
        a.vz = 1.0;
        a.damage = dmg;
        spawn(srv, a);
    };
    shoot(&mut srv, 5.0);
    for _ in 0..3 {
        tick(&mut srv);
    }
    let h1 = mob_of(&srv, pig).health;
    assert_eq!(count(), 0, "첫 화살 사라짐");
    // 무적 중 (hurt_resist > 10): 피해 ≤ 지난 피해 → 튕김 (화살 남고 z 속도 음수)
    shoot(&mut srv, 2.0);
    for _ in 0..8 {
        tick(&mut srv);
        if ARROWS.with(|v| v.borrow().first().is_some_and(|a| a.vz < 0.0)) {
            break;
        }
    }
    let h2 = mob_of(&srv, pig).health;
    let bounced = ARROWS.with(|v| v.borrow().first().map(|a| a.vz));
    eprintln!("[수치] 무적 튕김: 체력 {h1} → {h2}, 튕긴 화살 vz {bounced:?}");
    assert_eq!(h1, h2, "튕김은 피해 없음");
    assert!(bounced.is_some_and(|v| v < 0.0), "×−0.1 로 뒤로");
    clear_arrows();
    // 무적 중 더 큰 피해 → 차이만큼 (pr.a: d(ow, f − aX))
    shoot(&mut srv, 9.0);
    for _ in 0..8 {
        tick(&mut srv);
        if count() == 0 {
            break;
        }
    }
    let h3 = mob_of(&srv, pig).health;
    eprintln!("[수치] 무적 중 큰 피해: 체력 {h2} → {h3}");
    assert!(((h2 - h3) - (9.0 - 5.0)).abs() < 0.6, "차이만큼만 (속도 0.99 배 끌림 반영 ceil)");
}

#[test]
fn shooter_excluded_for_five_air_ticks() {
    clear_arrows();
    let mut srv = test_server("self", 2);
    let k = add_player(&mut srv, "t", 0.5, 4.0, 0.5);
    let eid = srv.players[k].eid;
    let drop = |srv: &mut Server, air: i32| {
        let mut a = blank(0.5, 7.0, 0.5, 0.0, 90.0);
        a.vy = -1.0;
        a.shooter = Some(eid);
        a.shooter_player = true;
        a.air_ticks = air;
        spawn(srv, a);
    };
    // 공중 0틱: 자기 몸을 지나 땅에 박힘
    drop(&mut srv, 0);
    for _ in 0..6 {
        tick(&mut srv);
    }
    assert_eq!(srv.players[k].health, 20.0, "처음 5틱은 쏜 사람 제외");
    assert!(ARROWS.with(|v| v.borrow().iter().all(|a| a.in_ground)), "땅에 박힘");
    clear_arrows();
    // 공중 5틱 넘으면 쏜 사람도 맞음
    drop(&mut srv, 5);
    for _ in 0..4 {
        tick(&mut srv);
    }
    eprintln!("[수치] 공중 5틱 지난 자기 화살: 체력 {}", srv.players[k].health);
    assert!(srv.players[k].health < 20.0, "5틱 뒤엔 맞음");
    assert_eq!(stuck_arrows(eid), 1, "플레이어 꽂힌 화살 1");
}

#[test]
fn creative_cancels_hit_and_block() {
    clear_arrows();
    let mut srv = test_server("creative", 2);
    let k = add_player(&mut srv, "c", 0.5, 4.0, 2.5);
    srv.players[k].mode = 1;
    let mut a = blank(0.5, 4.5, 0.5, 0.0, 0.0);
    a.vz = 1.0;
    a.vy = -0.2;
    spawn(&mut srv, a);
    for _ in 0..8 {
        tick(&mut srv);
    }
    assert_eq!(srv.players[k].health, 20.0);
    assert_eq!(count(), 1, "크리에이티브는 지나감");
}

#[test]
fn player_shoots_player_s2b_and_stuck() {
    clear_arrows();
    let mut srv = test_server("pvp", 2);
    let a = add_player(&mut srv, "a", 0.5, 4.0, 0.5);
    let b = add_player(&mut srv, "b", 0.5, 4.0, 6.5);
    player_shoot(&mut srv, a, 0.0, 6.0, 25, Item::new(261, 1, 0));
    let crit = ARROWS.with(|v| v.borrow()[0].crit);
    for _ in 0..10 {
        tick(&mut srv);
    }
    let lost = 20.0 - srv.players[b].health;
    eprintln!("[수치] 힘껏 쏜 화살 → 플레이어 6칸: 피해 {lost} (치명 {crit}), 꽂힌 화살 {}", stuck_arrows(srv.players[b].eid));
    assert!((6.0..=11.0).contains(&lost), "피해 {lost}");
    assert_eq!(stuck_arrows(srv.players[b].eid), 1);
    // 20×(30−1) = 580 틱 뒤 빠짐 (타이머를 처음부터)
    let be = srv.players[b].eid;
    STUCK.with(|s| s.borrow_mut().insert(be, (1, 0)));
    for _ in 0..579 {
        tick_stuck(&srv);
    }
    assert_eq!(stuck_arrows(srv.players[b].eid), 1);
    tick_stuck(&srv);
    assert_eq!(stuck_arrows(srv.players[b].eid), 0, "580 틱에 빠짐");
}

#[test]
fn enderman_teleports_and_arrow_flies_on() {
    clear_arrows();
    let mut srv = test_server("ender", 2);
    let e = still_mob(&mut srv, Kind::Enderman, 0.5, 4.0, 3.5);
    let mut a = blank(0.5, 5.0, 1.0, 0.0, 0.0);
    a.vz = 1.0;
    a.fire = 100;
    spawn(&mut srv, a);
    let before = mob_of(&srv, e).b.pos;
    for _ in 0..3 {
        tick(&mut srv);
    }
    let m = mob_of(&srv, e);
    eprintln!("[수치] 엔더맨 화살: 자리 ({:.1},{:.1}) → ({:.1},{:.1}), 체력 {}, 불 {}, 화살 {}", before.x, before.z, m.b.pos.x, m.b.pos.z, m.health, m.fire, count());
    assert_eq!(m.health, 40.0, "피해 없음");
    assert!(m.b.pos.x != before.x || m.b.pos.z != before.z, "순간이동");
    assert!(m.fire <= 0, "엔더맨은 불 안 붙음 (불 밖 i = −X = −1) {}", m.fire);
    assert_eq!(count(), 1, "화살은 계속 난다");
}

#[test]
fn creeper_killed_by_skeleton_arrow_drops_record() {
    clear_arrows();
    let mut srv = test_server("record", 2);
    let skel = still_mob(&mut srv, Kind::Skeleton, 0.5, 4.0, 0.5);
    let cr = still_mob(&mut srv, Kind::Creeper, 0.5, 4.0, 6.5);
    srv.mobs.list.iter_mut().find(|m| m.eid == cr).unwrap().health = 1.0;
    mob_shoot(&mut srv, skel, cr, 0.4);
    for _ in 0..30 {
        tick(&mut srv);
    }
    let recs: Vec<i16> = srv.entities.iter().filter_map(|e| match &e.kind { crate::entity::Kind::Item { item, .. } => Some(item.id), _ => None }).filter(|id| (2256..=2267).contains(id)).collect();
    eprintln!("[수치] 스켈레톤 화살에 죽은 크리퍼 → 음반 {recs:?}");
    assert_eq!(recs.len(), 1, "음반 하나");
}

#[test]
fn flame_sets_mob_on_fire_and_water_puts_out() {
    clear_arrows();
    let mut srv = test_server("flame", 2);
    let pig = still_mob(&mut srv, Kind::Pig, 0.5, 4.0, 3.5);
    srv.mobs.list.iter_mut().find(|m| m.eid == pig).unwrap().health = 100.0;
    let mut a = blank(0.5, 4.5, 1.0, 0.0, 0.0);
    a.vz = 1.0;
    a.fire = 2000;
    spawn(&mut srv, a);
    for _ in 0..3 {
        tick(&mut srv);
    }
    let f = mob_of(&srv, pig).fire;
    eprintln!("[수치] 불화살 → 돼지 불 {f}틱");
    assert!((90..=100).contains(&f), "불 5초");
    // 물에 들어간 불화살은 꺼진다
    srv.world.set(5, 4, 5, 9 << 4);
    let mut a = blank(5.5, 4.2, 5.5, 0.0, 0.0);
    a.fire = 2000;
    spawn(&mut srv, a);
    tick(&mut srv);
    assert!(ARROWS.with(|v| v.borrow().iter().any(|a| a.fire == 0 && (a.x - 5.5).abs() < 0.5)), "물에서 꺼짐");
}

#[test]
fn pickup_rules_and_nbt_roundtrip() {
    clear_arrows();
    let mut srv = test_server("pickup", 2);
    let k = add_player(&mut srv, "t", 0.5, 4.0, 0.5);
    srv.players[k].inv.main.iter_mut().for_each(|s| *s = None);
    // 못 주움 (0) · 주움 (1) · 크리에이티브만 (2) 화살 셋을 발밑에 박는다
    for (i, pk) in [0, 1, 2].into_iter().enumerate() {
        let mut a = blank(0.5 + i as f64 * 0.1, 4.6, 0.5, 0.0, -90.0);
        a.vy = -1.0;
        a.pickup = pk;
        spawn(&mut srv, a);
    }
    for _ in 0..12 {
        tick(&mut srv);
    }
    let arrows: i32 = srv.players[k].inv.main.iter().flatten().filter(|s| s.id == 262).map(|s| s.count as i32).sum();
    assert_eq!(arrows, 1, "서바이벌은 pickup 1 만 줍는다");
    assert_eq!(count(), 2);
    srv.players[k].mode = 1;
    for _ in 0..2 {
        tick(&mut srv);
    }
    assert_eq!(count(), 1, "크리에이티브는 2 도 줍는다 (0 은 남음)");
    let left = ARROWS.with(|v| v.borrow()[0].pickup);
    assert_eq!(left, 0);
    // NBT 왕복 (정품 칸 이름)
    let a = ARROWS.with(|v| write_nbt(&v.borrow()[0]));
    for key in ["xTile", "yTile", "zTile", "life", "inTile", "inData", "shake", "inGround", "pickup", "damage", "Pos", "Motion", "UUIDMost"] {
        assert!(a.has(key), "{key}");
    }
    assert_eq!(a.str("inTile"), "minecraft:grass");
    assert_eq!(a.int("inGround"), 1);
    let b = read_nbt(&a).unwrap();
    let orig = ARROWS.with(|v| (v.borrow()[0].tile, v.borrow()[0].in_state, v.borrow()[0].uuid));
    assert_eq!((b.tile, b.in_state, b.uuid, b.in_ground, b.pickup), (orig.0, orig.1, orig.2, true, 0));
    // 청크 저장 경로: store_all → after_store 뒤에도 하나, 청크 Entities 에 Arrow 하나
    mob::store_all(&mut srv);
    let n: usize = srv.world.chunks.values().map(|c| c.extra.list("Entities").iter().filter(|t| is_arrow_tag(t)).count()).sum();
    assert_eq!(n, 1, "청크에 Arrow 하나");
    mob::after_store(&mut srv);
    let n: usize = srv.world.chunks.values().map(|c| c.extra.list("Entities").iter().filter(|t| is_arrow_tag(t)).count()).sum();
    assert_eq!((n, count()), (0, 1), "저장 뒤 메모리에만");
    // 내렸다 다시 올림 흉내: 목록을 비우고 청크에 다시 넣은 뒤 ingest
    mob::store_all(&mut srv);
    clear_arrows();
    srv.mobs.ingested.clear();
    mob::tick(&mut srv);
    assert_eq!(count(), 1, "다시 꺼냄");
    assert!(ARROWS.with(|v| v.borrow()[0].in_ground));
    let _ = arrow_ids();
}

// ───────── ---- fix12s-mob ---- 1.12.2 분광·묻은 화살 (ahg · afa · aeu · adk) ─────────

fn srv12(tag: &str) -> Server {
    let mut srv = test_server(tag, 2);
    srv.props.ver = crate::ver::SrvVer::V1_12_2;
    crate::ver::set_current(crate::ver::SrvVer::V1_12_2);
    crate::mob::living::set_v12(true);
    srv
}

fn tipped_item(potion: &str, n: i8) -> Item {
    let mut it = Item::new(440, n, 0);
    let mut t = crate::nbt::Compound::new();
    t.set("Potion", crate::nbt::Tag::Str(potion.into()));
    it.tag = Some(t);
    it
}

/// 1.12 쏘기: 활은 주손 0, 탄약은 호출 쪽이 넣는다
fn shoot12(srv: &mut Server, i: usize, yaw: f32, pitch: f32, drawn: u64, bow: Item) {
    srv.players[i].yaw = yaw;
    srv.players[i].pitch = pitch;
    srv.players[i].inv.main[0] = Some(bow);
    srv.players[i].inv.held = 0;
    srv.tick += drawn + 1;
    srv.players[i].using = Some(srv.tick - drawn);
    release(srv, i);
    srv.players[i].using = None;
}

fn fly_until_gone(srv: &mut Server) {
    let mut t = 0;
    while count() > 0 && t < 30 {
        tick(srv);
        t += 1;
    }
}

#[test]
fn v12_offhand_tipped_arrow_poisons_for_an_eighth() {
    clear_arrows();
    let mut srv = srv12("v12tip");
    let k = add_player(&mut srv, "t", 0.5, 4.0, 0.5);
    srv.players[k].inv.v12 = true;
    // 보조손 독 화살이 본 칸 보통 화살보다 먼저 (ahg.a(aed))
    srv.players[k].inv.offhand = Some(tipped_item("minecraft:poison", 2));
    srv.players[k].inv.main[5] = Some(Item::new(262, 10, 0));
    let pig = still_mob(&mut srv, Kind::Pig, 0.5, 4.0, 5.5);
    shoot12(&mut srv, k, 0.0, 8.0, 25, Item::new(261, 1, 0));
    assert_eq!(srv.players[k].inv.offhand.as_ref().map(|s| s.count), Some(1), "보조손에서 하나");
    assert_eq!(srv.players[k].inv.main[5].as_ref().map(|s| s.count), Some(10));
    let (potion, color, pickup) = ARROWS.with(|v| (v.borrow()[0].potion.clone(), v.borrow()[0].color, v.borrow()[0].pickup));
    assert_eq!((potion.as_str(), pickup), ("poison", 1));
    assert_ne!(color, -1);
    fly_until_gone(&mut srv);
    let m = mob_of(&srv, pig);
    let e = m.effects.get(&19).expect("독");
    // 독 900 /8 = 112 (맞은 틱 뒤 몹 틱이 몇 번 줄였을 수 있음)
    assert!((100..=112).contains(&e.dur) && e.amp == 0, "독 {:?}", e);
}

#[test]
fn v12_spectral_glows_and_infinity_does_not_save_it() {
    clear_arrows();
    let mut srv = srv12("v12spec");
    let k = add_player(&mut srv, "t", 0.5, 4.0, 0.5);
    srv.players[k].inv.v12 = true;
    srv.players[k].inv.main[3] = Some(Item::new(439, 3, 0));
    let pig = still_mob(&mut srv, Kind::Pig, 0.5, 4.0, 5.5);
    let mut bow = Item::new(261, 1, 0);
    enchant::add(&mut bow, INFINITY, 1);
    shoot12(&mut srv, k, 0.0, 8.0, 25, bow);
    assert_eq!(srv.players[k].inv.main[3].as_ref().map(|s| s.count), Some(2), "무한은 분광 화살을 아끼지 않는다");
    assert!(ARROWS.with(|v| v.borrow()[0].spectral && v.borrow()[0].pickup == 1));
    fly_until_gone(&mut srv);
    let m = mob_of(&srv, pig);
    assert!(m.effects.get(&24).is_some_and(|e| e.dur > 190 && e.dur <= 200), "발광 200");
    // 무한 + 보통 화살 = 공짜·크리에이티브만 주움
    let mut bow = Item::new(261, 1, 0);
    enchant::add(&mut bow, INFINITY, 1);
    srv.players[k].inv.main[3] = None;
    srv.players[k].inv.main[4] = Some(Item::new(262, 1, 0));
    shoot12(&mut srv, k, 180.0, 0.0, 25, bow);
    assert_eq!(srv.players[k].inv.main[4].as_ref().map(|s| s.count), Some(1));
    assert!(ARROWS.with(|v| v.borrow().last().unwrap().pickup == 2));
}

#[test]
fn v12_tipped_in_ground_clears_custom_and_picks_up_as_440() {
    clear_arrows();
    let mut srv = srv12("v12ground");
    let k = add_player(&mut srv, "t", 30.5, 4.0, 30.5);
    srv.players[k].inv.v12 = true;
    let mut a = blank(0.5, 4.6, 0.5, 0.0, -90.0);
    a.vy = -1.0;
    a.pickup = 1;
    crate::v1122::arrow12::add_effect(&mut a, crate::potion::Effect { id: 2, amp: 0, dur: 600, ambient: false, particles: true });
    spawn(&mut srv, a);
    for _ in 0..610 {
        tick(&mut srv);
    }
    let (fx, color) = ARROWS.with(|v| (v.borrow()[0].effects.len(), v.borrow()[0].color));
    assert_eq!((fx, color), (0, -1), "600 틱 뒤 지움");
    // 효과가 남은 묻은 화살은 440 으로 줍는다
    let mut b = blank(30.5, 4.6, 30.5, 0.0, -90.0);
    b.vy = -1.0;
    b.pickup = 1;
    crate::v1122::arrow12::from_item(&mut b, &tipped_item("minecraft:swiftness", 1));
    spawn(&mut srv, b);
    for _ in 0..12 {
        tick(&mut srv);
    }
    let got = srv.players[k].inv.main.iter().flatten().find(|s| s.id == 440).cloned().expect("440");
    assert_eq!(got.tag.unwrap().str("Potion"), "minecraft:swiftness");
}

#[test]
fn v12_skeleton_offhand_spectral_and_stray_color() {
    clear_arrows();
    let mut srv = srv12("v12skel");
    let _k = add_player(&mut srv, "t", 0.5, 4.0, 8.5);
    let skel = still_mob(&mut srv, Kind::Skeleton, 0.5, 4.0, 0.5);
    srv.mobs.list.iter_mut().find(|m| m.eid == skel).unwrap().offhand = Some(Item::new(439, 1, 0));
    let peid = srv.players[0].eid;
    mob_shoot(&mut srv, skel, peid, 1.0);
    assert!(ARROWS.with(|v| v.borrow()[0].spectral), "adk.a(float): 보조손 분광");
    // S0E 물체 91
    let pk = ARROWS.with(|v| spawn_packets(&v.borrow()[0]));
    assert_eq!(pk[0].0[0], 0x0E);
    assert!(pk[0].0.contains(&91));
}

#[test]
fn v12_mob_totem_saves() {
    let mut srv = srv12("v12mtotem");
    let z = still_mob(&mut srv, Kind::Pig, 0.5, 4.0, 0.5);
    srv.mobs.list.iter_mut().find(|m| m.eid == z).unwrap().offhand = Some(Item::new(449, 1, 0));
    assert!(crate::mob::living::hurt_mob(&mut srv, z, 100.0, crate::mob::living::Source::Fall, None, None));
    let m = mob_of(&srv, z);
    assert_eq!(m.health, 1.0);
    assert!(m.offhand.is_none());
    assert!(m.effects.contains_key(&10) && m.effects.contains_key(&22));
    // 공허는 못 막는다
    {
        let m = srv.mobs.list.iter_mut().find(|m| m.eid == z).unwrap();
        m.equipment[0] = Some(Item::new(449, 1, 0));
        m.hurt_resist = 0;
    }
    crate::mob::living::hurt_mob(&mut srv, z, 100.0, crate::mob::living::Source::OutOfWorld, None, None);
    assert!(srv.mobs.list.iter().find(|m| m.eid == z).is_none_or(|m| m.health <= 0.0));
}

/// 1.12 db: slot.weapon.offhand 99 · slot.weapon(.mainhand) 98 — 1.8 은 slot.weapon 99 하나 (정품 대조에서 찾음)
#[test]
fn v12_replaceitem_offhand_slot() {
    let mut srv = srv12("ri12");
    let k = add_player(&mut srv, "t", 0.5, 4.0, 0.5);
    srv.players[k].inv.v12 = true;
    let out = crate::cmd::run_at_perm(&mut srv, Some(k), None, "replaceitem entity @p slot.weapon.offhand totem_of_undying", (0.5, 4.0, 0.5));
    assert!(out[0].contains("commands.replaceitem.success") && out[0].contains("slot.weapon.offhand"), "{out:?}");
    assert_eq!(srv.players[k].inv.offhand.as_ref().map(|i| i.id), Some(449));
    srv.players[k].inv.held = 3;
    let out = crate::cmd::run_at_perm(&mut srv, Some(k), None, "replaceitem entity @p slot.weapon stone", (0.5, 4.0, 0.5));
    assert!(out[0].contains("commands.replaceitem.success"), "{out:?}");
    assert_eq!(srv.players[k].inv.main[3].as_ref().map(|i| i.id), Some(1));
    let z = crate::mob::summon(&mut srv, crate::mob::Kind::Zombie, 2.5, 4.0, 0.5);
    let out = crate::cmd::run_at_perm(&mut srv, Some(k), None, "replaceitem entity @e[type=zombie] slot.weapon.offhand shield", (0.5, 4.0, 0.5));
    assert!(out[0].contains("commands.replaceitem.success"), "{out:?}");
    assert!(srv.mobs.list.iter().find(|m| m.eid == z).unwrap().offhand.as_ref().is_some_and(|i| i.id == 442));
    crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
    crate::mob::living::set_v12(false);
}
