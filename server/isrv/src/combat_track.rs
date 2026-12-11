//! ---- fix12s-core ---- 전투 추적기 (audit712 #7 · #51) — 정품 1.8.9 ov / 1.12.2 uq CombatTracker 그대로.
//! 플레이어가 피해를 받을 때마다 기록(ou/uo CombatEntry)을 쌓고, 산 엔티티에게 맞으면 전투 시작(S42 0 ENTER_COMBAT),
//! 맞은 지 100틱(전투 중이면 300틱)이 지나거나 죽으면 기록을 비우며 전투 중이었으면 전투 끝(S42 1 END_COMBAT: 걸린 틱 · 가장 센 상대).
//! 죽는 한 방은 정품도 trackDamage 첫 줄 g() 가 체력 0 을 보고 먼저 비우므로 END_COMBAT 이 ENTITY_DIED 보다 먼저 간다.
//! 1.9 이후 서버(1.12.2·1.16.5)는 죽을 때 oq.a(ur) 첫 줄의 ENTITY_DIED(S42 2 → 1.12 0x2D: 죽은 eid · 상대 · 사망 메시지)도 보낸다 —
//! 정품 1.12 클라는 이걸 받아야 사망 화면에 원인 글을 띄운다(bib.a(jo)). 1.8.9 lf.a(ow) 는 ENTITY_DIED 를 안 보낸다(그대로).
//! 1.7.10 은 와이어(v1710 Down)가 0x42 를 버린다 (1.7 에 없는 패킷).
//!
//! 정품과 다른 점 (미확인): 상대는 `v5::event::set_attacker` 로 넘어온 eid (근접·화살 쏜 쪽·물약 던진 쪽·몹 근접)만 —
//! 크리퍼 폭발·가스트 화염구처럼 isrv 가 때린 쪽을 안 넘기는 피해는 정품과 달리 「엔티티 없는 피해」로 센다.

use crate::proto::Out;
use crate::server::Server;

/// ou/uo CombatEntry 중 쓰는 칸: 때린 쪽(ow.j()/ur.j() getEntity), 맞기 전 체력(uo.c — 정품 c() 가 이 값을 「센 정도」로 비교한다)
#[derive(Clone, Debug)]
struct Entry {
    attacker: Option<i32>,
    attacker_player: bool,
    attacker_living: bool,
    health: f32,
}

/// ov / uq
#[derive(Clone, Debug, Default)]
pub struct Tracker {
    entries: Vec<Entry>,
    /// c lastDamageTime
    last: u64,
    /// d combatStartTime
    start: u64,
    /// e combatEndTime
    end: u64,
    /// f inCombat
    in_combat: bool,
    /// g takingDamage
    taking: bool,
}

fn send42(srv: &Server, i: usize, o: Out) {
    srv.players[i].conn.send(o);
}

impl Tracker {
    /// uq.c() getBestAttacker: 플레이어 중 c() 가장 큰 것이 산 것 전체 최대의 1/3 이상이면 그 플레이어, 아니면 산 것 중 최대
    pub fn best_attacker(&self) -> Option<i32> {
        let (mut liv, mut pl): (Option<i32>, Option<i32>) = (None, None);
        let (mut lv, mut pv) = (0.0f32, 0.0f32);
        for e in &self.entries {
            if e.attacker_player && (pl.is_none() || e.health > pv) {
                pv = e.health;
                pl = e.attacker;
            }
            if e.attacker_living && (liv.is_none() || e.health > lv) {
                lv = e.health;
                liv = e.attacker;
            }
        }
        if pl.is_some() && pv >= lv / 3.0 {
            pl
        } else {
            liv
        }
    }
    /// uq.f() getCombatDuration
    fn duration(&self, now: u64) -> i32 {
        if self.in_combat { now as i64 - self.start as i64 } else { self.end as i64 - self.start as i64 }.clamp(i32::MIN as i64, i32::MAX as i64) as i32
    }
}

/// 때린 쪽 eid → (플레이어인가, 산 엔티티인가)
fn classify(srv: &Server, eid: i32) -> (bool, bool) {
    if srv.players.iter().any(|p| p.eid == eid) {
        return (true, true);
    }
    (false, srv.mobs.list.iter().any(|m| m.eid == eid))
}

fn alive(srv: &Server, i: usize) -> bool {
    let p = &srv.players[i];
    !p.dead && p.health > 0.0
}

/// uq.g() reset: 맞고 있었는데 죽었거나 오래(100 / 전투 중 300틱) 안 맞았으면 비움. 전투 중이었으면 oq.k() → S42 END_COMBAT
pub fn reset_check(srv: &mut Server, i: usize) {
    let now = srv.players[i].ticks_existed;
    let alive = alive(srv, i);
    let t = &mut srv.players[i].combat;
    let limit = if t.in_combat { 300 } else { 100 };
    if t.taking && (!alive || now.saturating_sub(t.last) > limit) {
        let was = t.in_combat;
        t.taking = false;
        t.in_combat = false;
        t.end = now;
        if was {
            // oq.k(): jo(uq, END_COMBAT) — 걸린 틱 f(), 상대 c() (없으면 -1)
            let (d, k) = (t.duration(now), t.best_attacker().unwrap_or(-1));
            let mut o = Out::id(0x42);
            o.varint(1).varint(d).i32(k);
            send42(srv, i, o);
        }
        srv.players[i].combat.entries.clear();
    }
}

/// uq.a(ur, float 체력, float 피해) trackDamage — vp.d(ur, float) 에서 체력이 실제로 줄 때 (줄기 전 체력)
pub fn track(srv: &mut Server, i: usize, attacker: i32, health_before: f32) {
    reset_check(srv, i);
    let attacker = (attacker >= 0).then_some(attacker);
    let (pl, liv) = attacker.map(|e| classify(srv, e)).unwrap_or((false, false));
    let now = srv.players[i].ticks_existed;
    let alive = alive(srv, i);
    let t = &mut srv.players[i].combat;
    t.entries.push(Entry { attacker, attacker_player: pl, attacker_living: liv, health: health_before });
    t.last = now;
    t.taking = true;
    // uo.f(): 출처 엔티티가 vp(산 것)면 전투 — 처음이면 oq.j() → S42 ENTER_COMBAT
    if liv && !t.in_combat && alive {
        t.in_combat = true;
        t.start = now;
        t.end = now;
        let mut o = Out::id(0x42);
        o.varint(0);
        send42(srv, i, o);
    }
}

/// oq.a(ur) onDeath 첫 줄 (1.9 이후만): jo(uq, ENTITY_DIED, showDeathMessages) — 규칙이 꺼져 있으면 빈 글 (ho(""))
pub fn on_death_v19(srv: &mut Server, i: usize, death_json: &str, show: bool) {
    let eid = srv.players[i].eid;
    let k = srv.players[i].combat.best_attacker().unwrap_or(-1);
    let mut o = Out::id(0x42);
    o.varint(2).varint(eid).i32(k).string(if show { death_json } else { r#"{"text":""}"# });
    send42(srv, i, o);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn best_attacker_prefers_player_over_third() {
        let mut t = Tracker::default();
        t.entries.push(Entry { attacker: Some(7), attacker_player: false, attacker_living: true, health: 20.0 });
        t.entries.push(Entry { attacker: Some(9), attacker_player: true, attacker_living: true, health: 7.0 });
        assert_eq!(t.best_attacker(), Some(9), "7 >= 20/3");
        t.entries[1].health = 6.0;
        assert_eq!(t.best_attacker(), Some(7), "6 < 20/3 → 몹");
        t.entries.clear();
        t.entries.push(Entry { attacker: None, attacker_player: false, attacker_living: false, health: 20.0 });
        assert_eq!(t.best_attacker(), None);
    }

    fn add(srv: &mut Server) -> (usize, std::sync::mpsc::Receiver<crate::conn::Msg>) {
        let (conn, rx) = crate::conn::Conn::test();
        let eid = 1 + srv.players.len() as i32;
        let mut p = crate::player::Player::new(eid, format!("p{eid}"), eid as u128, conn);
        p.joined = true;
        p.y = 4.0;
        srv.players.push(p);
        (srv.players.len() - 1, rx)
    }

    /// 받은 S42 본문들 (id 뒤)
    fn s42(rx: &std::sync::mpsc::Receiver<crate::conn::Msg>) -> Vec<Vec<u8>> {
        let mut v = Vec::new();
        while let Ok(m) = rx.try_recv() {
            if let crate::conn::Msg::Packet(b) = m {
                if b.first() == Some(&0x42) {
                    v.push(b[1..].to_vec());
                }
            }
        }
        v
    }

    fn run(ver: crate::ver::SrvVer) -> Vec<Vec<u8>> {
        crate::ver::set_current(ver);
        let mut srv = crate::server::test_server(&format!("ctrack-{}", ver.name()), 0);
        srv.props.ver = ver;
        let (v, rv) = add(&mut srv);
        let (a, _ra) = add(&mut srv);
        let aeid = srv.players[a].eid;
        let mob = r#"{"translate":"death.attack.player","with":["p1","p2"]}"#;
        crate::v5::event::set_attacker(aeid);
        crate::tick::hurt(&mut srv, v, 4.0, mob, false);
        let mut got = s42(&rv);
        assert_eq!(got, vec![vec![0]], "산 상대에게 맞으면 ENTER_COMBAT 한 번");
        srv.players[v].hurt_time = 0;
        crate::v5::event::set_attacker(aeid);
        crate::tick::hurt(&mut srv, v, 100.0, mob, false);
        got.extend(s42(&rv));
        crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
        got
    }

    #[test]
    fn v112_sends_end_then_entity_died() {
        let got = run(crate::ver::SrvVer::V1_12_2);
        assert_eq!(got.len(), 3, "{got:?}");
        // 죽는 한 방: uq.a 첫 줄 g() 가 체력 0(aC() 거짓)을 보고 먼저 비움 → END_COMBAT(1, 걸린 틱 0, 상대 2) 가 ENTITY_DIED 앞
        let mut b = crate::proto::Buf::new(&got[1]);
        assert_eq!((b.varint().unwrap(), b.varint().unwrap(), b.i32().unwrap()), (1, 0, 2));
        // ENTITY_DIED: 2, eid 1, 상대 2 (int — 비운 뒤 새로 쌓인 기록 하나), 사망 메시지
        let mut b = crate::proto::Buf::new(&got[2]);
        assert_eq!((b.varint().unwrap(), b.varint().unwrap(), b.i32().unwrap()), (2, 1, 2));
        assert!(b.string(32767).unwrap().contains("death.attack.player"));
    }

    #[test]
    fn v189_enter_end_without_entity_died() {
        let got = run(crate::ver::SrvVer::V1_8_9);
        assert_eq!(got.len(), 2, "1.8.9 lf.a(ow) 는 ENTITY_DIED 없이 ENTER·END 만 {got:?}");
        assert_eq!(got[1][0], 1);
    }
}
