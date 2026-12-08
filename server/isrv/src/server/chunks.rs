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
        let v = self.players[i].view;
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

    pub(super) fn stream_chunks(&mut self, i: usize) {
        if !self.players[i].joined || self.players[i].v5.holds_chunks() {
            return;
        }
        let (pcx, pcz) = self.players[i].chunk();
        let v = self.players[i].view;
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
                if !self.world.is_loaded(x, z) {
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
                if populates {
                    for dx in -1..=1 {
                        for dz in -1..=1 {
                            self.world.load_chunk(x + dx, z + dz);
                        }
                    }
                } else {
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
            .filter(|t| matches!(t.str("id"), "Sign" | "MobSpawner" | "Control" | "Beacon" | "Skull" | "FlowerPot" | "Banner"))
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
                o.pos(x, y, z).varint(self.world.get(x, y, z) as i32);
                o
            } else {
                let mut o = Out::id(0x22);
                o.i32(cx).i32(cz).varint(v.len() as i32);
                for &(x, y, z) in &v {
                    o.u8((((x & 15) << 4) | (z & 15)) as u8).u8(y as u8).varint(self.world.get(x, y, z) as i32);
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
