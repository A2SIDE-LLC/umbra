//! 예약 틱 저장 (청크 Level.TileTicks — 정품 anj AnvilChunkLoader).
//! 쓰기 anj.a(amy, adm, dn): le.a(amy, false) = 청크 x·z 를 2칸 넓힌 상자 [(cx<<4)−2, (cx<<4)+16) 안의 예약 틱
//! (지우지 않음 — 이웃 청크에도 겹쳐 들어간다), 각 {i: 블록 이름, x, y, z, t: 때 − 세계 시각, p: 우선순위}.
//! 읽기 anj.a(adm, dn): i 가 문자열이면 afh.b(이름) 아니면 afh.c(번호), adm.b(cj, afh, t, p) scheduleBlockUpdate
//! (불러온 상자 검사 없음, 같은 (자리, 블록)이 이미 있으면 안 넣음 — tick::Scheduled.add_due).

use crate::nbt::{Compound, Tag};
use crate::server::Server;

/// 새로 읽힌 청크의 TileTicks 를 예약 틱으로 (mob::tick 첫머리, 청크 extra 에서 뺀다)
pub fn ingest(srv: &mut Server) {
    let keys: Vec<(i32, i32)> = srv.world.chunks.iter().filter(|(_, c)| c.extra.has("TileTicks")).map(|(k, _)| *k).collect();
    let now = srv.tick;
    for k in keys {
        let Some(c) = srv.world.chunks.get_mut(&k) else { continue };
        let Some(Tag::List(_, list)) = c.extra.remove("TileTicks") else { continue };
        for t in list.iter().filter_map(|t| t.compound()) {
            let id = match t.get("i") {
                // ---- mods v5 3단계 ---- 이름공간 있는 v5 블록 이름
                Some(Tag::Str(s)) if s.split_once(':').is_some_and(|(ns, _)| ns != "minecraft") => crate::block::block_by_name(s),
                Some(Tag::Str(s)) => crate::cmd_build::block_or_id(s).map(|b| b.0),
                Some(_) => Some(t.int("i") as u16).filter(|&n| n < 4096),
                None => None,
            };
            let Some(id) = id else { continue };
            let due = (now as i64 + t.int("t")).max(0) as u64;
            crate::tick::schedule_at(t.int("x") as i32, t.int("y") as i32, t.int("z") as i32, id, due, t.int("p") as i32);
        }
    }
}

/// 저장 직전: 불러온 청크마다 TileTicks 를 써 둔다 (after_store 가 다시 뺀다)
pub fn store_all(srv: &mut Server) {
    let now = srv.tick as i64;
    let keys: Vec<(i32, i32)> = srv.world.chunks.keys().copied().collect();
    for (cx, cz) in keys {
        let (x0, z0) = ((cx << 4) - 2, (cz << 4) - 2);
        let ticks = crate::tick::pending_in(x0, (cx << 4) + 15, z0, (cz << 4) + 15);
        if ticks.is_empty() {
            continue;
        }
        let list: Vec<Tag> = ticks
            .iter()
            .map(|&(due, prio, x, y, z, id)| {
                let row = crate::block::row(id);
                let name = if !row.known {
                    String::new()
                } else if id >= crate::v5::block::BLOCK_FIRST {
                    // ---- mods v5 3단계 ---- v5 블록 이름은 이미 `모드id:이름`
                    row.name.to_string()
                } else {
                    format!("minecraft:{}", row.name)
                };
                let mut t = Compound::new();
                t.set("i", Tag::Str(name));
                t.set("x", Tag::Int(x));
                t.set("y", Tag::Int(y));
                t.set("z", Tag::Int(z));
                t.set("t", Tag::Int((due as i64 - now) as i32));
                t.set("p", Tag::Int(prio));
                Tag::Compound(t)
            })
            .collect();
        if let Some(c) = srv.world.chunks.get_mut(&(cx, cz)) {
            c.extra.set("TileTicks", Tag::List(10, list));
            c.dirty = true;
        }
    }
}

/// 저장 뒤: 써 둔 TileTicks 를 다시 뺀다 (안 그러면 다음 ingest 가 또 넣는다)
pub fn after_store(srv: &mut Server) {
    for c in srv.world.chunks.values_mut() {
        c.extra.remove("TileTicks");
    }
}

#[cfg(test)]
mod tests {
    use crate::server::test_server;

    /// 저장 → 다시 읽기: 남은 때·우선순위·블록이 그대로, 이웃 청크 2칸 겹침
    #[test]
    fn tileticks_round_trip() {
        let mut srv = test_server("tileticks", 2);
        srv.tick = 100;
        crate::tick::schedule_at(1, 4, 1, 93, 105, -1);
        crate::tick::schedule_at(17, 4, 1, 8, 130, 0);
        super::store_all(&mut srv);
        let t0 = srv.world.chunks.get(&(0, 0)).unwrap().extra.list("TileTicks").to_vec();
        let t1 = srv.world.chunks.get(&(1, 0)).unwrap().extra.list("TileTicks").to_vec();
        // (1,4,1) 은 청크 0 에만, (17,4,1) 은 청크 1 과 (x 16−2..) 이웃 청크 0 에도 (x 17 > 15 이라 0 은 아님)
        assert_eq!(t0.len(), 1);
        assert_eq!(t1.len(), 1, "{t1:?}");
        let c = t0[0].compound().unwrap();
        assert_eq!(c.str("i"), "minecraft:unpowered_repeater");
        assert_eq!((c.int("t"), c.int("p")), (5, -1));
        // 경계 2칸: x = 15 는 청크 1 상자(14..) 안
        crate::tick::schedule_at(15, 4, 1, 8, 140, 0);
        super::store_all(&mut srv);
        assert_eq!(srv.world.chunks.get(&(1, 0)).unwrap().extra.list("TileTicks").len(), 2);
        // 비우고 다시 읽기 (20 틱 뒤)
        let saved: Vec<_> = [(0, 0), (1, 0)].iter().map(|k| (*k, srv.world.chunks.get(k).unwrap().extra.get("TileTicks").cloned())).collect();
        super::after_store(&mut srv);
        let mut fresh = crate::tick::Scheduled::default();
        crate::tick::swap_sched(&mut fresh);
        assert_eq!(crate::tick::scheduled_count(), 0);
        srv.tick = 200;
        for (k, t) in saved {
            srv.world.chunks.get_mut(&k).unwrap().extra.set("TileTicks", t.unwrap());
        }
        super::ingest(&mut srv);
        // 겹친 (15,4,1) 은 한 번만
        assert_eq!(crate::tick::scheduled_count(), 3);
        let p = crate::tick::pending_in(0, 20, 0, 2);
        assert!(p.contains(&(205, -1, 1, 4, 1, 93)), "{p:?}");
        assert!(p.contains(&(230, 0, 17, 4, 1, 8)), "{p:?}");
        assert!(!srv.world.chunks.get(&(0, 0)).unwrap().extra.has("TileTicks"));
    }
}
