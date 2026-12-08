//! 떨어진 아이템(정품 uz EntityItem)의 불·용암·물·선인장 — pk.K onEntityUpdate · pk.d moveEntity 끝 · uz.a(ow, float)

use crate::nbt::Tag;
use crate::server::Server;

fn srv(tag: &str) -> Server {
    crate::randtick::tests::overworld(tag)
}

fn step(s: &mut Server, n: usize) {
    for _ in 0..n {
        s.tick += 1;
        crate::entity::tick_entities(s);
    }
}

fn items(s: &Server) -> Vec<&crate::entity::Entity> {
    s.entities.iter().filter(|e| !e.removed && matches!(e.kind, crate::entity::Kind::Item { .. })).collect()
}

fn tag(s: &Server) -> crate::nbt::Compound {
    crate::entity::write_tag(items(s)[0])
}

fn short(t: &crate::nbt::Compound, k: &str) -> i64 {
    match t.get(k) {
        Some(Tag::Short(v)) => *v as i64,
        other => panic!("{k} 가 short 가 아님: {other:?}"),
    }
}

/// 정품 uz.a(dn): Health 가 없으면 e = 0 (어떤 피해에도 바로 사라짐) — 그래서 시험 소환엔 Health:5s 를 넣는다
fn summon(s: &mut Server, x: f64, y: f64, z: f64, extra: &str) {
    summon_raw(s, x, y, z, &format!("Health:5s,{extra}"));
}

fn summon_raw(s: &mut Server, x: f64, y: f64, z: f64, extra: &str) {
    let sep = if extra.is_empty() { "" } else { "," };
    crate::cmd::run(s, None, &format!("summon Item {x} {y} {z} {{Item:{{id:stone,Count:1}}{sep}{extra}}}"));
    assert_eq!(items(s).len(), 1, "소환됨");
}

/// uz.e = 5 (새 아이템 체력), 불 밖에서 한 틱 돌면 pk.d 끝에서 i = -X = -1
#[test]
fn new_item_health_5_fire_minus_1() {
    let mut s = srv("if-health");
    crate::entity::spawn_item_motion(&mut s, 0.5, 4.0, 0.5, crate::proto::Item::new(1, 1, 0), 0.0, 0.0, 0.0);
    assert_eq!(short(&tag(&s), "Health"), 5);
    step(&mut s, 1);
    let t = tag(&s);
    assert_eq!(short(&t, "Health"), 5);
    assert_eq!(short(&t, "Fire"), -1);
}

/// 용암 칸 안: pk.M → 용암 4 + setFire(15), 같은 틱 pk.d 끝 isFlammableWithin → 불 1 → 체력 0 → J()
#[test]
fn item_in_lava_burns_away() {
    let mut s = srv("if-lava");
    for y in 2..=3 {
        crate::tick::set_block_quiet(&mut s, 0, y, 0, 11 << 4);
    }
    summon(&mut s, 0.5, 3.5, 0.5, "Motion:[0.0d,0.0d,0.0d]");
    step(&mut s, 3);
    assert!(items(&s).is_empty(), "용암에 타 사라짐");
}

/// 용암 위로 떨군 아이템: 바닥 용암에 닿으면 몇 틱 안에 사라진다
#[test]
fn item_dropped_onto_lava_pool_burns() {
    let mut s = srv("if-lava-drop");
    for x in -2..=2 {
        for z in -2..=2 {
            crate::tick::set_block_quiet(&mut s, x, 3, z, 11 << 4);
        }
    }
    crate::entity::spawn_item(&mut s, 0.0, 6.0, 0.0, crate::proto::Item::new(1, 1, 0), false);
    step(&mut s, 60);
    assert!(items(&s).is_empty(), "용암에 떨어져 사라짐");
}

/// 불 블록 안: 매 틱 pk.f(1) → uz.a(inFire, 1) — 무적 시간 없음, 5 틱째 사라짐
#[test]
fn item_in_fire_block_dies_after_5_ticks() {
    let mut s = srv("if-fire");
    crate::tick::set_block_quiet(&mut s, 0, 4, 0, 51 << 4);
    summon(&mut s, 0.5, 4.0, 0.5, "Motion:[0.0d,0.0d,0.0d]");
    step(&mut s, 4);
    assert_eq!(items(&s).len(), 1);
    assert_eq!(short(&tag(&s), "Health"), 1);
    assert!(short(&tag(&s), "Fire") > 0, "불붙음");
    step(&mut s, 1);
    assert!(items(&s).is_empty(), "불에 타 사라짐");
}

/// 타는 아이템(Fire 100)이 물에 들면: pk.K 불 틱 (100 % 20 == 0 → 1 피해) 뒤 pk.d 끝에서 젖었으니 i = -1 (random.fizz)
#[test]
fn water_puts_out_burning_item() {
    let mut s = srv("if-water");
    crate::tick::set_block_quiet(&mut s, 0, 4, 0, 9 << 4);
    summon(&mut s, 0.5, 4.0, 0.5, "Fire:100s,Motion:[0.0d,0.0d,0.0d]");
    step(&mut s, 1);
    let t = tag(&s);
    assert_eq!(short(&t, "Fire"), -1, "물에서 꺼짐");
    assert_eq!(short(&t, "Health"), 4, "꺼지기 전 불 틱 1 피해");
}

/// 마른 곳에서 타는 아이템: 20 틱마다 1 — Fire 는 1 씩 준다
#[test]
fn burning_item_counts_down_and_takes_fire_ticks() {
    let mut s = srv("if-burn");
    summon(&mut s, 0.5, 4.0, 0.5, "Fire:100s,Motion:[0.0d,0.0d,0.0d]");
    step(&mut s, 1);
    let t = tag(&s);
    assert_eq!(short(&t, "Fire"), 99);
    assert_eq!(short(&t, "Health"), 4);
    step(&mut s, 20);
    let t = tag(&s);
    assert_eq!(short(&t, "Fire"), 79);
    assert_eq!(short(&t, "Health"), 3);
}

/// Invulnerable 아이템 (pk.b(ow)) 은 용암에서도 안 사라진다
#[test]
fn invulnerable_item_survives_lava() {
    let mut s = srv("if-invul");
    for y in 1..=3 {
        crate::tick::set_block_quiet(&mut s, 0, y, 0, 11 << 4);
    }
    summon(&mut s, 0.5, 3.5, 0.5, "Invulnerable:1b,Motion:[0.0d,0.0d,0.0d]");
    step(&mut s, 40);
    assert_eq!(items(&s).len(), 1);
    assert_eq!(short(&tag(&s), "Health"), 5);
}

/// 선인장 (afo.a(adm, cj, alz, pk) → a(ow.h, 1)): pk.Q doBlockCollisions 칸 안에 닿으면 매 틱 1
#[test]
fn cactus_destroys_item() {
    let mut s = srv("if-cactus");
    crate::tick::set_block_quiet(&mut s, 1, 4, 0, 81 << 4);
    summon(&mut s, 0.92, 4.0, 0.5, "Motion:[0.0d,0.0d,0.0d]");
    step(&mut s, 4);
    assert_eq!(items(&s).len(), 1);
    step(&mut s, 1);
    assert!(items(&s).is_empty(), "선인장에 사라짐");
}

/// 불붙은 아이템은 메타 0 번 bit0 를 보낸다 (pk.K 의 b(0, i > 0)), 꺼지면 0
#[test]
fn burning_item_sends_fire_flag() {
    let mut s = srv("if-flag");
    let rx = crate::randtick::tests::add_player(&mut s, 0.5, 4.0, 3.5);
    summon(&mut s, 0.5, 4.0, 0.5, "Fire:3s,Motion:[0.0d,0.0d,0.0d]");
    let eid = items(&s)[0].eid;
    let mut head = vec![0x1Cu8];
    let mut v = eid as u32;
    loop {
        let b = (v & 0x7F) as u8;
        v >>= 7;
        if v == 0 {
            head.push(b);
            break;
        }
        head.push(b | 0x80);
    }
    let flags = |rx: &std::sync::mpsc::Receiver<crate::conn::Msg>| -> Vec<u8> {
        let mut out = Vec::new();
        while let Ok(m) = rx.try_recv() {
            if let crate::conn::Msg::Packet(p) = m {
                if p.starts_with(&head) && p.len() >= head.len() + 2 && p[head.len()] == 0x00 {
                    out.push(p[head.len() + 1]);
                }
            }
        }
        out
    };
    assert_eq!(flags(&rx), vec![1], "소환 S1C 에 불 플래그");
    step(&mut s, 1);
    assert!(flags(&rx).is_empty(), "안 바뀌면 다시 안 보냄");
    step(&mut s, 5);
    assert_eq!(flags(&rx), vec![0], "다 타서 꺼짐");
    // 불 칸에 들면 pk.d 끝 i++ (−1 → 0 → setFire(8)) 로 다시 켜짐
    crate::tick::set_block_quiet(&mut s, 0, 4, 0, 51 << 4);
    step(&mut s, 1);
    assert_eq!(flags(&rx), vec![1], "불 칸에서 다시 켜짐");
}

/// 정품: Health 없이 소환한 아이템은 체력 0 — 불 칸 첫 틱에 사라진다
#[test]
fn summoned_item_without_health_dies_on_first_hit() {
    let mut s = srv("if-nohp");
    crate::tick::set_block_quiet(&mut s, 0, 4, 0, 51 << 4);
    summon_raw(&mut s, 0.5, 4.0, 0.5, "Motion:[0.0d,0.0d,0.0d]");
    assert_eq!(short(&tag(&s), "Health"), 0);
    step(&mut s, 1);
    assert!(items(&s).is_empty());
}

/// ---- item-motion ---- 남쪽으로 오르는 계단(53:2) 줄 위: 북쪽 칸 높은 쪽 모서리(z 2.0 까지)에 걸친 아이템은 그 윗면(11.0)에 멈춘다
/// (상자 가운데 칸 = 공기, 겹친 상자 없음 → pushOutOfBlocks 안 함)
#[test]
fn item_rests_on_stair_edge() {
    let mut s = srv("if-stairs");
    for z in 1..=3 {
        crate::tick::set_block_quiet(&mut s, 0, 9, z, 1 << 4);
        crate::tick::set_block_quiet(&mut s, 0, 10, z, (53 << 4) | 2);
    }
    crate::entity::spawn_item_motion(&mut s, 0.31, 11.2, 2.09, crate::proto::Item::new(1, 1, 0), 0.0, 0.0, 0.0);
    let mut ys = Vec::new();
    for _ in 0..40 {
        step(&mut s, 1);
        let e = items(&s)[0];
        ys.push((e.y, e.vy, e.on_ground));
    }
    let e = items(&s)[0];
    assert_eq!(e.y, 11.0, "{ys:?}");
}
