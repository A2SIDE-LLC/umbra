//! [예제 · 판 5 · 보통] 몹 하나 (모델·애니·떨굼). 전체 표: mods-examples/README.md
//!
//! v5 5단계 예제 — 몹 하나 `puff` (docs/lanes/mods-v5.md §14).
//! - 등록(`common`, 양쪽 같음): 히트박스 0.6×0.9, 체력 8, 공격 2, 경험치 3, 떨굼은 정품 아이템(슬라임볼 0..2·실 50%).
//! - 모양(`client`): 직접 만든 puff.bbmodel + puff.png(파이썬으로 칠함) + puff.animation.json(쉬기·걷기). 정품 에셋 없음.
//! - 서버 동작(`ent_hook`): 정품 몹 작업 두 개를 모드 쪽에서 그대로 옮긴 것 —
//!   rl EntityAIAttackOnCollide.e (대상 보기 30/30, 4+rand(7) 틱마다 길 다시 찾기, 닿으면 20틱 쿨다운으로 공격)
//!   와 rz EntityAIWander (길이 없을 때 1/120 확률로 tc.a(10,7) 무작위 자리 — 정품의 bh() idle≥100 검사·몹 자기 난수 대신 세계 난수는 다름). 대상은 8칸 안 가장 가까운 플레이어.
//! - 몹마다 모드 바이트(저장됨): [0] 공격 쿨다운 · [1] 길 다시 찾기 틱 · [2..4] 맞은 횟수 u16 · [4..6] 때린 횟수 u16.
#![no_std]

use mc189_mod_sdk::srvblock as sb;
use mc189_mod_sdk::srvent::{self as se, ev, Hook};
use mc189_mod_sdk::{ent, mc189_mod_v5, mc189_res, reg};

mc189_res!(
    "puff.bbmodel" => include_bytes!("puff.bbmodel"),
    "puff.png" => include_bytes!("puff.png"),
    "puff.animation.json" => include_bytes!("puff.animation.json"),
);

pub const PUFF: &str = "{\"name\":\"puff\",\"width\":0.6,\"height\":0.9,\"health\":8,\"speed\":0.25,\"attack\":2,\"xp\":3,\
\"hooks\":[\"tick\",\"hurt\",\"spawn\"],\
\"drops\":[{\"item\":\"minecraft:slime_ball\",\"count\":[0,2]},{\"item\":\"minecraft:string\",\"chance\":0.5}]}";

const DATA_LEN: usize = 6;

fn common() {
    reg::entity_def(PUFF);
}

fn client() {
    ent::model_json("{\"entity\":\"puff\",\"model\":\"puff.bbmodel\",\"texture\":\"puff.png\",\"clips\":\"puff.animation.json\",\"idle\":\"idle\",\"walk\":\"walk\"}");
}

fn load(eid: i32) -> [u8; DATA_LEN] {
    let mut d = [0u8; DATA_LEN];
    let _ = se::data_get(eid, &mut d);
    d
}

fn bump(d: &mut [u8; DATA_LEN], at: usize) {
    let v = u16::from_le_bytes([d[at], d[at + 1]]).saturating_add(1);
    d[at..at + 2].copy_from_slice(&v.to_le_bytes());
}

fn hook(h: &Hook) -> i32 {
    let eid = h.eid;
    match h.ev {
        ev::SPAWN => {
            se::data_set(eid, &[0u8; DATA_LEN]);
        }
        ev::HURT => {
            let mut d = load(eid);
            bump(&mut d, 2);
            se::data_set(eid, &d);
        }
        ev::TICK => tick(eid),
        _ => {}
    }
    0
}

fn tick(eid: i32) {
    let Some(me) = se::info(eid) else { return };
    let mut d = load(eid);
    // 대상 고르기 (정품 EntityAINearestAttackableTarget 쪽 — 거리 8, 보여야 함)
    let mut target = se::target(eid).and_then(|t| se::info(t).filter(|i| i.alive && !i.invulnerable).map(|i| (t, i)));
    if target.is_none() {
        se::set_target(eid, None);
        if let Some(p) = se::nearest_player(eid, 8.0).filter(|&p| se::can_see(eid, p)) {
            se::set_target(eid, Some(p));
            target = se::info(p).map(|i| (p, i));
        }
    }
    match target {
        // rl.e
        Some((t, ti)) => {
            se::look_at(eid, ti.x, ti.y + ti.height as f64 * 0.85, ti.z, 30.0, 30.0);
            let dsq = (ti.x - me.x) * (ti.x - me.x) + (ti.y - me.y) * (ti.y - me.y) + (ti.z - me.z) * (ti.z - me.z);
            let reach = (me.width * 2.0 * (me.width * 2.0) + ti.width) as f64;
            d[1] = d[1].saturating_sub(1);
            if se::can_see(eid, t) && d[1] == 0 {
                let mut h = 4 + sb::rand(7);
                if dsq > 1024.0 {
                    h += 10;
                } else if dsq > 256.0 {
                    h += 5;
                }
                if !se::nav_to_entity(eid, t, 1.0) {
                    h += 15;
                }
                d[1] = h.clamp(0, 255) as u8;
            }
            d[0] = d[0].saturating_sub(1);
            if dsq <= reach && d[0] == 0 {
                d[0] = 20;
                if se::attack(eid, t) {
                    bump(&mut d, 4);
                }
            }
        }
        // rz EntityAIWander.a (nextInt(120) — 세계 난수 sb::rand) → c() tryMoveToXYZ
        None => {
            if se::nav_idle(eid) && sb::rand(120) == 0 {
                if let Some((x, y, z)) = se::random_pos(eid, 10, 7) {
                    se::nav_to(eid, x, y, z, 1.0);
                }
            }
        }
    }
    se::data_set(eid, &d);
}

mc189_mod_v5!(
    id = "mob_basic",
    name = "몹 예제",
    version = "1.0.0",
    description = "v5 5단계 예제 몹 puff",
    authors = ["shino"],
    common = common,
    client = client,
    ent_hook = hook,
);
