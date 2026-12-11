//! 청크 보내기 (PlayerManager + EntityPlayerMP.onUpdate 의 loadedChunks) · 블록 변경 모아 보내기 · 추적

use super::*;

impl Server {
    /// 시야 사각형의 요청 목록을 만든다. 정품 lc.a(lf) 는 시야 사각형 전체를 x→z 순서로 `lf.f` 에 넣고,
    /// lc.b(lf) 가 나선 순서로 다시 줄 세운다. 여기서는 거리순(동률은 x,z)으로 줄 세운다 — 정품과 같은
    /// 집합, 다른 순서 (docs/lanes/rs-mt.md 「정품과 다른 점」). 각 청크마다 3×3 을 넣는 것은 정품
    /// EntityPlayerMP 가 `world.a(x,z)`(provideChunk→populate) 를 부를 때 이웃이 없으면 그 자리에서
    /// 만들기 때문 — 미리 시켜 두면 장식(ensure)이 서버 스레드에서 지형을 만들지 않는다.
    pub(super) fn rebuild_requests(&mut self, i: usize) {
        let (pcx, pcz) = self.players[i].chunk();
        // ---- s1165b ---- 1.16.5 는 시야 + 1 (ver::chunk_send_extra)
        let v = self.players[i].view + self.props.ver.chunk_send_extra();
        let populates = self.world.gen.populates();
        let mut view = Vec::with_capacity(((2 * v + 1) * (2 * v + 1)) as usize);
        for x in pcx - v..=pcx + v {
            for z in pcz - v..=pcz + v {
                view.push((x, z));
            }
        }
        view.sort_by_key(|&(x, z)| ((x - pcx) * (x - pcx) + (z - pcz) * (z - pcz), x, z));
        let mut list = Vec::with_capacity(view.len() * 9);
        let mut seen = HashSet::new();
        for (x, z) in view {
            if populates {
                for dx in -1..=1 {
                    for dz in -1..=1 {
                        if seen.insert((x + dx, z + dz)) {
                            list.push((x + dx, z + dz));
                        }
                    }
                }
            } else if seen.insert((x, z)) {
                list.push((x, z));
            }
        }
        self.players[i].req_list = list;
        self.players[i].req_at = 0;
        self.players[i].req_pos = (pcx, pcz);
        self.players[i].req_dim = self.world.dim;
        // 자리를 옮겼으면 옛 자리에서 시킨 것 중 아무도 안 보는 것을 그만둔다 (정품 lc.c(lf))
        let mut keep = HashSet::new();
        for p in &self.players {
            keep.extend(p.req_list.iter().copied());
        }
        self.world.retain_jobs(&keep);
    }

    /// ---- fix12s-content ---- 1.12 ou.b 술어: 이 청크를 보는 플레이어 중 관전이 아니거나 spectatorsGenerateChunks 가 참인
    /// 사람이 있으면 새로 만든다 (ot.a(boolean) → 거짓이면 ld.b 불러오기만). 1.8.9 는 늘 참
    pub(super) fn may_generate(&self, i: usize, x: i32, z: i32) -> bool {
        if !crate::v1122::item::on() || !self.players[i].spectator() || self.level.rule_bool("spectatorsGenerateChunks") {
            return true;
        }
        self.players.iter().enumerate().any(|(j, p)| {
            j != i && p.joined && !p.spectator() && p.req_dim == self.world.dim && {
                let (cx, cz) = p.chunk();
                (x - cx).abs() <= p.view && (z - cz).abs() <= p.view
            }
        })
    }

    pub(super) fn stream_chunks(&mut self, i: usize) {
        if !self.players[i].joined || self.players[i].v5.holds_chunks() {
            return;
        }
        let (pcx, pcz) = self.players[i].chunk();
        let v = self.players[i].view + self.props.ver.chunk_send_extra();
        let parallel = self.world.workers() > 0;
        // 0) 요청 목록 (자리가 바뀌었거나 아직 안 만들었으면)
        let tq = crate::prof::Mark::new();
        if parallel {
            if self.players[i].req_pos != (pcx, pcz) || self.players[i].req_dim != self.world.dim || self.players[i].req_list.is_empty() {
                self.rebuild_requests(i);
            }
            // 1) 청크 생성을 작업 스레드에 맡긴다 (정품은 이 자리에서 동기로 만들지만, 지형은 순수 계산이라
            //    미리 시켜 두고 장식은 설치할 때 서버 스레드가 한다)
            let mut n = 0;
            while self.players[i].req_at < self.players[i].req_list.len() && n < REQ_PER_TICK {
                let (x, z) = self.players[i].req_list[self.players[i].req_at];
                self.players[i].req_at += 1;
                n += 1;
                if !self.world.is_loaded(x, z) && (self.world.stored(x, z) || self.may_generate(i, x, z)) {
                    self.world.request_chunk(x, z);
                }
            }
            // 2) 완료된 것 설치 (틱 예산 — 장식은 여기서 정품 순서대로)
            let t = crate::prof::Mark::new();
            self.world.pump_generation();
            t.done(&mut self.prof, "stream.pump");
        }
        tq.done(&mut self.prof, "stream.req");
        let ts = crate::prof::Mark::new();
        // ---- isrvscale ---- 지난번에 시야가 다 찼고 자리·시야·보낸 수가 그대로면 건너뛴다 (매 틱 (2v+1)² 조회 안 함)
        let key = (pcx, pcz, v, self.players[i].sent.len(), self.world.dim);
        if self.players[i].stream_done == Some(key) {
            return;
        }
        // 멀어진 청크 내리기 (S21 ground-up, 표 0)
        let gone: Vec<_> = self.players[i].sent.iter().filter(|(x, z)| (x - pcx).abs() > v || (z - pcz).abs() > v).copied().collect();
        for (x, z) in gone {
            self.players[i].sent.remove(&(x, z));
            let mut o = Out::id(0x21);
            o.i32(x).i32(z).bool(true).u16(0).varint(0);
            self.players[i].conn.send(o);
        }
        let mut want: Vec<(i32, i32)> = Vec::new();
        for x in pcx - v..=pcx + v {
            for z in pcz - v..=pcz + v {
                if !self.players[i].sent.contains(&(x, z)) {
                    want.push((x, z));
                }
            }
        }
        if want.is_empty() {
            self.players[i].stream_done = Some((pcx, pcz, v, self.players[i].sent.len(), self.world.dim));
            ts.done(&mut self.prof, "stream.scan");
            return;
        }
        ts.done(&mut self.prof, "stream.scan");
        let tsend = crate::prof::Mark::new();
        want.sort_by_key(|&(x, z)| ((x - pcx) * (x - pcx) + (z - pcz) * (z - pcz), x, z));
        // 정품: S26 한 번에 최대 10 청크
        want.truncate(10);
        let populates = self.world.gen.populates();
        if !parallel {
            // 병렬 생성기 없음: 정품 EntityPlayerMP.onUpdate 처럼 이 자리에서 world.a(x,z)
            for &(x, z) in &want {
                let gen = self.may_generate(i, x, z);
                if populates {
                    for dx in -1..=1 {
                        for dz in -1..=1 {
                            if gen || self.world.is_loaded(x + dx, z + dz) || self.world.stored(x + dx, z + dz) {
                                self.world.load_chunk(x + dx, z + dz);
                            }
                        }
                    }
                } else if gen || self.world.is_loaded(x, z) || self.world.stored(x, z) {
                    self.world.load_chunk(x, z);
                }
            }
        }
        // 정품 lf.f: 장식이 끝난(amy.i()) 청크만 보낸다 — 아니면 큐에 남겨 다음 틱에 다시 본다
        let mut send: Vec<(i32, i32)> = Vec::new();
        for &(x, z) in &want {
            match self.world.chunks.get(&(x, z)) {
                Some(c) if !populates || c.populated => send.push((x, z)),
                _ => {}
            }
        }
        if send.is_empty() {
            return;
        }
        let mut metas = Vec::new();
        let mut bodies = Vec::new();
        let t = crate::prof::Mark::new();
        for &(x, z) in &send {
            // 같은 청크를 여러 명에게 보낼 때 본문은 한 번만 만든다 (청크가 바뀌면 캐시가 무효)
            let Some((mask, d)) = self.world.chunk_body(x, z) else { continue };
            metas.push((x, z, mask));
            bodies.push(d);
        }
        t.done(&mut self.prof, "net.encode.s26");
        // 머리(패킷 id·청크 표)만 만들고 본문 조각은 쓰기 스레드가 이어 붙인다 —
        // 서버 틱에서 74KB×10 복사를 하지 않는다 (정품은 플레이어마다 새로 만들어 붙인다).
        // 주의: isrv 의 S26 은 정품 gx 와 달리 본문 앞에 길이 varint 를 쓰지 않는다
        // (클라 net.rs 0x26 도 그렇게 읽는다 — 예전부터 그랬다. docs/lanes/rs-perf2.md)
        let mut o = Out::id(0x26);
        o.bool(self.world.sky).varint(metas.len() as i32);
        for (x, z, m) in &metas {
            o.i32(*x).i32(*z).u16(*m);
        }
        self.players[i].conn.send_parts(o.0, bodies);
        for &k in &send {
            self.players[i].sent.insert(k);
            // ---- isflat ---- 1.16.5 모드: 1.8 번호로 못 담은 칸(보존 칸)을 청크 바로 뒤 S22 로 (v1165 와이어가 0x3B 로)
            crate::flat::send_keeps(self, i, k.0, k.1);
            // 표지판 등 블록 엔티티 내용
            crate::tile::send_chunk_tiles(self, i, k.0, k.1);
        }
        // ---- isrvscale ---- lf.l() 청크 보내기 뒤 la.a(lf, amy): 그 청크의 플레이어 항목이 이 사람을 다시 본다
        crate::ptrack::chunk_sent(self, i, &send);
        tsend.done(&mut self.prof, "stream.send");
    }

    pub fn resend_chunk(&mut self, cx: i32, cz: i32) {
        self.world.load_chunk(cx, cz);
        let t = crate::prof::Mark::new();
        let Some((mask, d)) = self.world.chunk_body(cx, cz) else { return };
        t.done(&mut self.prof, "net.encode.resend");
        let mut o = Out::id(0x21);
        o.i32(cx).i32(cz).bool(true).u16(mask).varint(d.len() as i32);
        // 본문은 조각으로 넘긴다 — 플레이어 수만큼 서버 스레드에서 복사하지 않는다
        for p in &self.players {
            if p.sent.contains(&(cx, cz)) {
                p.conn.send_parts(o.0.clone(), vec![d.clone()]);
            }
        }
        // ---- isflat ----
        for i in 0..self.players.len() {
            if self.players[i].sent.contains(&(cx, cz)) {
                crate::flat::send_keeps(self, i, cx, cz);
            }
        }
    }

    /// lc.a.b() 의 64 칸 갈래: `new go(청크, false, f)` 뒤 f 묶음 안의 타일 엔티티마다 설명 패킷
    pub(super) fn resend_sections(&mut self, cx: i32, cz: i32, mask: u16) {
        let Some(c) = self.world.chunks.get(&(cx, cz)) else { return };
        let (mask, d) = c.encode(false, mask);
        let d = std::sync::Arc::new(d);
        let mut o = Out::id(0x21);
        o.i32(cx).i32(cz).bool(false).u16(mask).varint(d.len() as i32);
        for p in &self.players {
            if p.sent.contains(&(cx, cz)) {
                p.conn.send_parts(o.0.clone(), vec![d.clone()]);
            }
        }
        let tiles: Vec<(i32, i32, i32)> = c
            .extra
            .list("TileEntities")
            .iter()
            .filter_map(|t| t.compound())
            // y_() 가 null 이 아닌 타일만 (aln 표지판·aky 스포너·akz 명령 블록·akv 신호기·alo 해골·alg 화분·aku 깃발)
            .filter(|t| matches!(t.str("id"), "Sign" | "MobSpawner" | "Control" | "Beacon" | "Skull" | "FlowerPot" | "Banner" | "Structure"))
            .map(|t| (t.int("x") as i32, t.int("y") as i32, t.int("z") as i32))
            .filter(|&(_, y, _)| (0..256).contains(&y) && mask & (1 << (y >> 4)) != 0)
            .collect();
        for (x, y, z) in tiles {
            crate::tile::send_update(self, x, y, z);
        }
    }

    /// PlayerInstance.update: 칸 하나 S23, 여러 개 S22, 64 개 이상이면 청크 통째
    pub(super) fn flush_block_changes(&mut self) {
        // 장식(populate)이 이미 보낸 청크를 바꿨으면 통째로 다시 보낸다
        for (cx, cz) in std::mem::take(&mut self.world.resend) {
            if self.players.iter().any(|p| p.sent.contains(&(cx, cz))) {
                self.resend_chunk(cx, cz);
            }
        }
        if self.world.changed.is_empty() {
            crate::tile::flush_updates(self);
            return;
        }
        let mut by: HashMap<(i32, i32), Vec<(i32, i32, i32)>> = HashMap::new();
        for (x, y, z) in std::mem::take(&mut self.world.changed) {
            let v = by.entry((x >> 4, z >> 4)).or_default();
            if !v.contains(&(x, y, z)) {
                v.push((x, y, z));
            }
        }
        for ((cx, cz), v) in by {
            if !self.players.iter().any(|p| p.sent.contains(&(cx, cz))) {
                continue;
            }
            let o = if v.len() >= 64 {
                // lc.a.b(): 64 칸이면 S21 groundUp=false + 바뀐 칸 묶음(f = 1 << (y >> 4) 누적)만, 그 묶음의 타일 엔티티 전부.
                // (예전엔 groundUp 청크 통째 — 클라가 틱마다 청크를 갈아 끼우고 타일을 다시 만들어 시계식 원커맨드에서 버벅였다)
                let mask = v.iter().fold(0u16, |m, &(_, y, _)| m | 1 << (y >> 4));
                self.resend_sections(cx, cz, mask);
                continue;
            } else if v.len() == 1 {
                let (x, y, z) = v[0];
                let mut o = Out::id(0x23);
                o.pos(x, y, z).varint(self.world.wire_state(x, y, z));
                o
            } else {
                let mut o = Out::id(0x22);
                o.i32(cx).i32(cz).varint(v.len() as i32);
                for &(x, y, z) in &v {
                    o.u8((((x & 15) << 4) | (z & 15)) as u8).u8(y as u8).varint(self.world.wire_state(x, y, z));
                }
                o
            };
            for p in &self.players {
                if p.sent.contains(&(cx, cz)) {
                    p.conn.send_raw(o.0.clone());
                }
            }
        }
        // 블록 변경 뒤에 타일 엔티티 (정품 PlayerInstance.b(): 블록 패킷 → 타일 패킷)
        crate::tile::flush_updates(self);
    }

    /// 다른 플레이어 보이기 — 정품 la.a() / lh.a(List) (ptrack.rs)
    pub(super) fn track_players(&mut self) {
        crate::ptrack::tick(self);
    }
}

/// 정품 `adm.c(int,int)` isSpawnChunk (adm.java:2651): 청크 중심 − 스폰 이 x·z 모두 −128..=128
pub(crate) fn is_spawn_chunk(cx: i32, cz: i32, sx: i32, sz: i32) -> bool {
    let dx = cx * 16 + 8 - sx;
    let dz = cz * 16 + 8 - sz;
    (-128..=128).contains(&dx) && (-128..=128).contains(&dz)
}

#[cfg(test)]
mod cmp1030_spawn_chunks {
    #[test]
    fn spawn_chunk_box_matches_vanilla() {
        // 스폰 (-243, 130): 청크 -19 의 중심 -296 은 -53 차이 → 붙잡음 (예전 ±2청크면 내렸다)
        assert!(super::is_spawn_chunk(-19, 12, -243, 130));
        // 경계: 중심 − 스폰 = 128 은 포함, 129 이상은 아님
        assert!(super::is_spawn_chunk(7, 0, 0, 0)); // 7*16+8 = 120
        assert!(super::is_spawn_chunk(-8, 0, 0, 0)); // -120
        assert!(!super::is_spawn_chunk(8, 0, 0, 0)); // 136
        assert!(!super::is_spawn_chunk(-9, 0, 0, 0)); // -136
        assert!(super::is_spawn_chunk(7, 0, -8, 0)); // 128
        assert!(!super::is_spawn_chunk(7, 0, -9, 0)); // 129
    }
}

/// ---- fix12s-content ---- 1.12 spectatorsGenerateChunks (ou.b 술어)
#[cfg(test)]
mod spectator_gen {
    #[test]
    fn spectator_does_not_generate_when_rule_false() {
        crate::ver::set_current(crate::ver::SrvVer::V1_12_2);
        let mut srv = crate::server::test_server("specgen", 1);
        let (conn, _rx) = crate::conn::Conn::test();
        let mut p = crate::player::Player::new(100, "s".into(), 100, conn);
        p.joined = true;
        p.mode = 3;
        p.view = 2;
        p.x = 4000.5;
        p.z = 4000.5;
        srv.players.push(p);
        let (cx, cz) = srv.players[0].chunk();
        srv.level.set_rule("spectatorsGenerateChunks", "false");
        srv.stream_chunks(0);
        assert!(!srv.world.is_loaded(cx, cz), "관전 + 규칙 거짓 → 새로 안 만듦");
        assert!(srv.players[0].sent.is_empty());
        assert!(!srv.may_generate(0, cx, cz));
        srv.level.set_rule("spectatorsGenerateChunks", "true");
        assert!(srv.may_generate(0, cx, cz));
        srv.stream_chunks(0);
        assert!(srv.world.is_loaded(cx, cz), "규칙 참 → 만듦");
        // 1.8.9 는 규칙과 상관없이 만든다
        crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
        srv.level.set_rule("spectatorsGenerateChunks", "false");
        assert!(srv.may_generate(0, cx + 50, cz));
        let _ = std::fs::remove_dir_all(crate::scratch().join(format!("srv-specgen-{}", std::process::id())));
    }
}

/// ---- gui1165 ---- 1.16.5 모드 비트 씨앗(1.12 아이템 435): 농지에 놓으면 비트(207)가 남고, 블록 바꿈이 1.16 와이어로 beetroots 상태가 된다
#[cfg(test)]
mod beet1165 {
    use crate::ver::{set_current, SrvVer};

    #[test]
    fn 비트_씨앗_놓기_와이어_1165() {
        set_current(SrvVer::V1_16_5);
        let mut srv = crate::server::test_server("beet1165", 1);
        let (conn, rx) = crate::conn::Conn::test();
        let mut p = crate::player::Player::new(9, "t".into(), 9, conn);
        p.joined = true;
        p.mode = 1;
        p.on_ground = true;
        p.x = 0.5;
        p.y = 100.0;
        p.z = 0.5;
        p.sent.insert((0, 0));
        srv.players.push(p);
        crate::tick::set_block(&mut srv, 0, 99, 2, 60 << 4);
        srv.flush_block_changes();
        let _ = rx.try_iter().count();
        let h = srv.players[0].inv.held;
        srv.players[0].inv.main[h] = Some(crate::proto::Item::new(435, 1, 0));
        crate::tick::place(&mut srv, 0, 0, 99, 2, 1, (0.5, 1.0, 0.5));
        assert_eq!(srv.world.get(0, 100, 2) >> 4, crate::v1122::blocks::BEETROOTS);
        srv.flush_block_changes();
        let mut w = crate::v1165::wire::S2c::playing();
        let mut seen = Vec::new();
        for m in rx.try_iter() {
            if let crate::conn::Msg::Packet(b) = m {
                for o in w.out(&b) {
                    let mut r = crate::proto::Buf::new(&o);
                    let id = r.varint().unwrap();
                    if id == 0x0B {
                        let v = r.i64().unwrap();
                        seen.push(((v >> 38) as i32, (v << 52 >> 52) as i32, (v << 26 >> 38) as i32, r.varint().unwrap()));
                    }
                }
            }
        }
        set_current(SrvVer::V1_8_9);
        assert!(seen.contains(&(0, 100, 2, 9223)), "1.16 블록 바꿈 {seen:?}");
    }
}
