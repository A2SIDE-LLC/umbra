//! 플레이어 속성 동기화 — S20 Entity Properties (PVP-DIFF 1).
//!
//! 정품 흐름 (1.8.9):
//! - qi ServersideAttributeMap.a(qc): 지켜보는 속성(qb.c() shouldWatch — vy.a maxHealth·vy.d movementSpeed)이 바뀌면(qh.f flagForUpdate:
//!   기본값이 바뀌거나 수정자를 넣고/뺄 때마다 — 같은 값이어도) dirty 집합 e 에 넣는다.
//! - lh EntityTrackerEntry.b(): dirty 집합이 비어 있지 않으면 `new ia(id, 집합)` 을 b(ff) = 지켜보는 사람 + 자기(lf)에게, 그리고 비운다.
//!   b() 는 lh.a(List) 에서 `m % c == 0 || ai || DataWatcher 바뀜` 일 때만 불린다 — 플레이어 c(updateFrequency) = 2.
//! - lh.b(lf) 새로 보게 될 때: S0C 뒤 `ia(id, qi.c())` = 지켜보는 속성 전부 (값이 안 바뀌었어도).
//! - 수정자: pr.d(boolean) setSprinting (662A6B8D… 0.3F op2, 있으면 빼고 참이면 넣기),
//!   pe.b/pe.a 물약 applyAttributesModifiersToEntity / remove — 신속 91AEAA56… 0.2F×(L+1) op2, 구속 7107DE5E… −0.15F×(L+1) op2.
//! - 기본값: wn.aX movementSpeed 0.1F (vy.d 기본 0.7 → 0.1 로 바뀌므로 새 lf 마다 dirty), maxHealth 20.
//!
//! isrv 차이(근사·미확인):
//! - 수정자 목록은 따로 들고 있지 않고 보낼 때 지금 상태(달리기·물약 표)로 만든다 — 넣기/빼기가 표와 같이 일어나므로 값은 같다.
//! - 속성 순서(dirty HashSet<qc>, qh 는 identity hash)는 정품도 실행마다 달라 고정 순서(최대 체력 → 이동 속도). 수정자 순서는
//!   정품 HashSet<qd>(UUID.hashCode, 16칸 버킷) 순서로 맞춘다 (같은 버킷 충돌 시 넣은 순서는 미확인).
//! - 체력 신장(21)의 maxHealth 수정자는 서버 최대 체력이 20 고정이라 안 넣는다(미구현).
//! - 받는 사람은 sync_meta 처럼 같은 차원 접속자 전부(broadcast) — 정품 트래커 범위(512) 근사.

use crate::proto::Out;
use crate::server::Server;

pub const MAX_HEALTH: u8 = 1;
pub const MOVE_SPEED: u8 = 2;

/// pr.a / pr.b sprintingSpeedBoostModifier
pub const SPRINT_UUID: u128 = 0x662A6B8D_DA3E_4C1C_8813_96EA6097278D;
/// pe.c speed
pub const SPEED_UUID: u128 = 0x91AEAA56_376B_4498_935B_2F7F68070635;
/// pe.d slowness
pub const SLOW_UUID: u128 = 0x7107DE5E_7CE8_4030_940E_514C1F160890;
/// pe.w healthBoost
pub const HEALTH_BOOST_UUID: u128 = 0x5D6F0BA2_1186_46AC_B896_C61C5CEE99CC;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Modifier {
    pub uuid: u128,
    pub amount: f64,
    pub op: u8,
}

/// java.util.UUID.hashCode → HashMap.hash → 16칸 버킷 번호
fn bucket(u: u128) -> u32 {
    let msb = (u >> 64) as u64 as i64;
    let lsb = u as u64 as i64;
    let hilo = msb ^ lsb;
    let h = ((hilo >> 32) as i32) ^ (hilo as i32);
    let h = (h ^ ((h as u32) >> 16) as i32) as u32;
    h & 15
}

/// movementSpeed 에 걸린 수정자 (qh.c() 순서)
pub fn speed_modifiers(srv: &Server, i: usize) -> Vec<Modifier> {
    let p = &srv.players[i];
    let mut v = Vec::new();
    // pr.d(boolean): 달리기 수정자 0.3F op2 (qd.a(false) — 저장 안 함, 보내기는 함)
    if p.sprinting {
        v.push(Modifier { uuid: SPRINT_UUID, amount: 0.3f32 as f64, op: 2 });
    }
    // pe.b(pr, qf, int): 새 qd(uuid, 이름, pe.a(L, qd) = qd.d() × (L+1), op)
    if let Some(l) = crate::potion::amplifier(p.eid, 1) {
        v.push(Modifier { uuid: SPEED_UUID, amount: 0.2f32 as f64 * (l + 1) as f64, op: 2 });
    }
    if let Some(l) = crate::potion::amplifier(p.eid, 2) {
        v.push(Modifier { uuid: SLOW_UUID, amount: -0.15f32 as f64 * (l + 1) as f64, op: 2 });
    }
    // 같은 버킷이면 넣은 순(안정 정렬)
    v.sort_by_key(|m| bucket(m.uuid));
    v
}

/// qh.f() flagForUpdate → qi.a(qc): dirty 에 넣기
pub fn mark(srv: &mut Server, i: usize, which: u8) {
    srv.players[i].attr_dirty |= which;
}

/// pr.d(boolean) setSprinting: 달리기 수정자가 있으면 빼고(qh.c → f), 참이면 넣는다(qh.b → f). 없는데 끄면 아무 일 없음
pub fn set_sprinting(srv: &mut Server, i: usize, on: bool) {
    let had = srv.players[i].sprinting;
    if had || on {
        mark(srv, i, MOVE_SPEED);
    }
    srv.players[i].sprinting = on;
}

/// ia(id, 속성들) 패킷
pub fn packet(srv: &Server, i: usize, which: u8) -> Out {
    let eid = srv.players[i].eid;
    let mut o = Out::id(0x20);
    o.varint(eid).i32(which.count_ones() as i32);
    if which & MAX_HEALTH != 0 {
        if let Some(l) = crate::potion::amplifier(eid, 21) {
            o.string("generic.maxHealth").f64(20.0).varint(1);
            o.uuid(HEALTH_BOOST_UUID).f64(4.0 * (l + 1) as f64).u8(0);
        } else {
            o.string("generic.maxHealth").f64(20.0).varint(0);
        }
    }
    if which & MOVE_SPEED != 0 {
        let mods = speed_modifiers(srv, i);
        o.string("generic.movementSpeed").f64(0.1f32 as f64).varint(mods.len() as i32);
        for m in mods {
            o.uuid(m.uuid).f64(m.amount).u8(m.op);
        }
    }
    o
}

/// lh.b(lf) 새 관찰자에게: qi.c() 지켜보는 속성 전부
pub fn spawn_packet(srv: &Server, i: usize) -> Out {
    packet(srv, i, MAX_HEALTH | MOVE_SPEED)
}

/// lh.a(List) 의 b() 자리: 플레이어 트래커 주기(c = 2, m 은 새 lf 부터 0) 이거나 이번 틱 DataWatcher 가 바뀌었으면,
/// dirty 속성을 자기 + 주변에 보내고 비운다
pub fn flush(srv: &mut Server, i: usize, meta_changed: bool) {
    let p = &srv.players[i];
    if p.attr_dirty == 0 || !p.joined {
        return;
    }
    // ticks_existed 는 이 틱 player_tick 앞에서 이미 +1 — 트래커 m 은 0 부터라 m = ticks_existed − 1
    let on_cycle = p.ticks_existed.wrapping_sub(1) % 2 == 0;
    if !on_cycle && !meta_changed {
        return;
    }
    let which = p.attr_dirty;
    let o = packet(srv, i, which);
    srv.players[i].attr_dirty = 0;
    // ---- isrvscale ---- lh.b(ff): 보는 사람 + 자기 (ptrack)
    crate::ptrack::send_watchers_and_self(srv, i, o);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Java: UUID.fromString("91AEAA56-376B-4498-935B-2F7F68070635").hashCode() 등으로 손계산한 버킷과 같은지 — 식만 확인
    #[test]
    fn bucket_matches_java_hash() {
        // hilo = msb ^ lsb; h = (int)(hilo>>32) ^ (int)hilo; spread = h ^ (h>>>16); & 15
        let u = SPRINT_UUID;
        let msb = 0x662A6B8D_DA3E_4C1Cu64 as i64;
        let lsb = 0x8813_96EA6097278Du64 as i64;
        let hilo = msb ^ lsb;
        let h = ((hilo >> 32) as i32) ^ (hilo as i32);
        let s = (h ^ ((h as u32 >> 16) as i32)) as u32 & 15;
        assert_eq!(bucket(u), s);
    }
}
