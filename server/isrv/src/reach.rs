//! C02 UseEntity 받는 쪽 검사 — 정품 lm.a(in) processUseEntity (lm.java:627-653):
//! 대상이 있으면 `b.t(대상)` canEntityBeSeen(눈 → 대상 눈 rayTraceBlocks 가 null) 이면 거리² < 36, 아니면 < 9 일 때만 처리.
//! 때리기(ATTACK)인데 대상이 아이템(uz)·경험치 구슬(pp)·화살(wq)·자기 자신이면 「Attempting to attack an invalid entity」 로 킥.
//! 거리는 pk.h(pk) getDistanceSqToEntity — 발 자리끼리. 눈 높이는 각 aS(): 플레이어 wn.aS (1.62, 잘 때 0.2, 웅크리면 −0.08),
//! 몹 Mob::eye_height, 갑옷 거치대 um.aS, 나머지 pk.aS = 높이 × 0.85.
//! 미확인: 그림·액자·끈 매듭(hanging)·용 조각·엔더 수정·화염구 처럼 아래 목록에 없는 대상은 여기서 거르지 않는다
//! (각 모듈이 따로 거리를 본다 — end.rs 는 36 만, 시야 없음).

use crate::server::Server;

pub enum Gate {
    /// 처리한다
    Pass,
    /// 정품처럼 아무것도 안 함 (멀거나 없음)
    Ignore,
    /// lm.c(String) 킥
    Kick,
}

struct Target {
    pos: (f64, f64, f64),
    /// aS() 눈 높이 (발에서)
    eye: f64,
    /// uz·pp·wq
    invalid: bool,
}

/// wn.aS()
pub fn player_eye(p: &crate::player::Player) -> f64 {
    let mut e = 1.62f32;
    if p.sleeping {
        e = 0.2;
    }
    if p.sneaking {
        e -= 0.08;
    }
    e as f64
}

fn find(srv: &Server, eid: i32) -> Option<Target> {
    if let Some(p) = srv.players.iter().find(|p| p.eid == eid && p.joined) {
        return Some(Target { pos: (p.x, p.y, p.z), eye: player_eye(p), invalid: false });
    }
    if let Some(m) = srv.mobs.list.iter().find(|m| m.eid == eid && !m.removed) {
        return Some(Target { pos: (m.b.pos.x, m.b.pos.y, m.b.pos.z), eye: m.eye_height() as f64, invalid: false });
    }
    if let Some(e) = srv.entities.iter().find(|e| e.eid == eid && !e.removed) {
        let invalid = matches!(e.kind, crate::entity::Kind::Item { .. });
        return Some(Target { pos: (e.x, e.y, e.z), eye: (e.h * 0.85) as f64, invalid });
    }
    if let Some(s) = srv.dims.here.stands.iter().find(|s| s.eid == eid && !s.removed) {
        return Some(Target { pos: (s.b.pos.x, s.b.pos.y, s.b.pos.z), eye: s.eye_height(), invalid: false });
    }
    // va 수레 a(0.98F, 0.7F) · ux 보트 a(1.5F, 0.6F) → 0.85 배
    let v = crate::vehicle::with(|s| {
        s.carts.iter().find(|c| c.eid == eid && !c.removed).map(|c| ((c.x, c.y, c.z), (0.7f32 * 0.85) as f64)).or_else(|| s.boats.iter().find(|b| b.eid == eid && !b.removed).map(|b| ((b.x, b.y, b.z), (0.6f32 * 0.85) as f64)))
    });
    if let Some((pos, eye)) = v {
        return Some(Target { pos, eye, invalid: false });
    }
    // wq 화살 a(0.5F, 0.5F)
    if let Some((_, _, x, y, z)) = crate::bow::list().into_iter().find(|a| a.0 == eid) {
        return Some(Target { pos: (x, y, z), eye: (0.5f32 * 0.85) as f64, invalid: true });
    }
    // pp 경험치 구슬 a(0.5F, 0.5F)
    if let Some((x, y, z)) = crate::xp::orb_pos(eid) {
        return Some(Target { pos: (x, y, z), eye: (0.5f32 * 0.85) as f64, invalid: true });
    }
    None
}

/// lm.a(in) 앞부분. action: 0 INTERACT, 1 ATTACK, 2 INTERACT_AT
pub fn gate(srv: &Server, i: usize, eid: i32, action: i32) -> Gate {
    let p = &srv.players[i];
    let me = p.eid == eid;
    let t = if me { Some(Target { pos: (p.x, p.y, p.z), eye: player_eye(p), invalid: true }) } else { find(srv, eid) };
    let Some(t) = t else { return Gate::Pass };
    // pr.t(pk): adm.a(aui, aui) rayTraceBlocks(눈, 대상 눈) == null (stopOnLiquid·ignoreBlockWithoutBoundingBox 둘 다 거짓)
    let from = (p.x, p.y + player_eye(p), p.z);
    let to = (t.pos.0, t.pos.1 + t.eye, t.pos.2);
    let seen = crate::bow::ray_blocks_as(srv, from, to, false).is_none();
    let limit = if seen { 36.0 } else { 9.0 };
    let d = (p.x - t.pos.0).powi(2) + (p.y - t.pos.1).powi(2) + (p.z - t.pos.2).powi(2);
    if d >= limit {
        return Gate::Ignore;
    }
    if action == 1 && t.invalid {
        return Gate::Kick;
    }
    Gate::Pass
}

/// gate 를 적용: 처리해도 되면 true. 킥이면 lm.c("Attempting to attack an invalid entity") + 서버 기록
pub fn allow(srv: &mut Server, i: usize, eid: i32, action: i32) -> bool {
    match gate(srv, i, eid, action) {
        Gate::Pass => true,
        Gate::Ignore => false,
        Gate::Kick => {
            // lm.java:644-645: c(...) 다음 d.f("Player " + 이름 + " tried to attack an invalid entity") (경고 기록)
            eprintln!("[isrv] Player {} tried to attack an invalid entity", srv.players[i].name);
            srv.players[i].conn.kick("Attempting to attack an invalid entity");
            false
        }
    }
}
