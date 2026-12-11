//! 서버 스레드의 틱 돌리기 (le MinecraftServer.run/tick)
//! run: 50ms 틱 고리 · do_tick: 한 틱 (접속 받기·패킷·세계·저장) · dim_tick: 차원 하나의 세계 틱 · shutdown: 끝낼 때 저장·내보내기

use super::*;

impl Server {
    pub(super) fn run(&mut self) {
        let mut next = Instant::now();
        let mut was_paused = false;
        loop {
            self.shared.last_tick_ms.store(crate::level::now_ms() as u64, Ordering::SeqCst);
            if self.shared.stop.load(Ordering::SeqCst) || self.stop_requested {
                self.shutdown();
                return;
            }
            if self.shared.save_req.swap(false, Ordering::SeqCst) {
                // Handle::save — 부른 쪽이 저장이 끝난 뒤 파일을 읽는다 (시험·검수용)
                self.save_all_flush();
                self.flush_conns();
            }
            if self.shared.paused.load(Ordering::SeqCst) {
                // bpo.A: 멈추는 순간 한 번 저장 (IntegratedServer: 일시정지 때 saveAllPlayerData + saveAllWorlds)
                if !was_paused {
                    self.save_all_flush();
                    was_paused = true;
                }
                self.flush_conns();
                std::thread::sleep(Duration::from_millis(5));
                next = Instant::now();
                continue;
            }
            if was_paused {
                was_paused = false;
                // 멈춘 동안 보낸 킵얼라이브 응답을 기다리지 않게 + 시간 제한 시계 다시 시작
                for p in &mut self.players {
                    p.last_recv_tick = self.tick;
                    p.keepalive = None;
                }
                next = Instant::now();
            }
            let t_tick = Instant::now();
            self.do_tick();
            // ---- isrvscale ---- 이번 틱에 쌓인 보낼 것을 연결마다 한 번에 (conn.rs Conn::flush)
            self.flush_conns();
            let us = t_tick.elapsed().as_micros() as u64;
            if us > 100_000 {
                self.slow_ticks.push((self.tick, us));
            }
            self.shared.tick_us_max.fetch_max(us, Ordering::SeqCst);
            self.shared.tick_us_sum.fetch_add(us, Ordering::SeqCst);
            self.shared.tick_us_n.fetch_add(1, Ordering::SeqCst);
            self.shared.ticks.fetch_add(1, Ordering::SeqCst);
            next += Duration::from_millis(50);
            let now = Instant::now();
            if next > now {
                std::thread::sleep(next - now);
            } else if now - next > Duration::from_millis(250) {
                // 밀려도 따라잡지 않는다 (빨리감기 없음)
                next = now;
            }
        }
    }

    /// ---- isrvscale ---- 모든 차원 접속자의 쌓인 패킷을 쓰기 스레드로 (틱 끝에 한 번)
    pub(crate) fn flush_conns(&self) {
        for p in crate::dim::all_players(self) {
            p.conn.flush();
        }
    }

    pub(super) fn shutdown(&mut self) {
        self.flush_conns();
        for p in crate::dim::all_players(self) {
            p.conn.kick("Server closed");
        }
        // 종료 저장은 전부 기다린다 (정품 t(): saveAllWorlds 뒤 저장 핸들 flush)
        self.save_all_flush();
        if !self.slow_ticks.is_empty() {
            let list: Vec<String> = self.slow_ticks.iter().take(20).map(|(t, us)| format!("{t}틱 {:.0}ms", *us as f64 / 1000.0)).collect();
            eprintln!("[isrv] 100ms 넘은 틱 {}개: {}", self.slow_ticks.len(), list.join(", "));
        }
        self.prof.report("종료 — 서버 구간");
        if self.prof.on {
            for w in std::iter::once(&self.world).chain(self.dims.parked.iter().map(|s| &s.world)) {
                if let Some((n, busy, wait, jobs)) = w.pool_stats() {
                    eprintln!(
                        "[prof] 생성 워커 차원 {}: {n}개, 작업 {jobs}개, 계산 {:.1} ms (워커당 {:.1} ms), 큐 대기 평균 {:.2} ms",
                        w.dim,
                        busy as f64 / 1000.0,
                        if n > 0 { busy as f64 / 1000.0 / n as f64 } else { 0.0 },
                        if jobs > 0 { wait as f64 / 1000.0 / jobs as f64 } else { 0.0 }
                    );
                }
            }
        }
        self.world.prof.report("종료 — 세계 0 구간");
        if self.prof.on {
            let (hits, misses) = self.world.packet_cache_hits();
            let (n, bytes) = self.world.packet_cache_stats();
            eprintln!("[prof] 청크 패킷 캐시: 적중 {hits} 빗나감 {misses}, {n}칸 {:.1} MiB", bytes as f64 / 1048576.0);
        }
        for s in &mut self.dims.parked {
            let d = s.world.dim;
            s.world.prof.report(&format!("종료 — 차원 {d} 구간"));
        }
        std::thread::sleep(Duration::from_millis(30));
        self.players.clear();
    }

    pub(super) fn do_tick(&mut self) {
        self.tick += 1;
        // ---- isrvscale ---- 장식 예산을 「이 틱에 남은 시간」으로 (아래 dim_tick)
        TICK_T.with(|t| {
            let mut v = t.get();
            if let (Some(s), Some(e)) = (v.start, v.stream_end) {
                // 지난 틱의 「청크 보내기 뒤 ~ 틱 끝」 시간 (몹·트래커·저장 …) 이동 평균
                let post = s.elapsed().as_secs_f64() * 1000.0 - e.duration_since(s).as_secs_f64() * 1000.0;
                v.post_ms = v.post_ms * 0.8 + post.max(0.0) * 0.2;
            }
            v.start = Some(Instant::now());
            v.stream_end = None;
            t.set(v);
        });
        // 정품 MinecraftServer.A(): profiler.startSection("root") 부터. 구간 이름·순서는
        // B() 의 jobs → levels(세계마다 timeSync/tick/tracker) → connection → players → tickables,
        // 그 뒤 save → tallying → snooper. isrv 는 차원 루프 안에서 패킷·플레이어를 처리하므로
        // connection/players 는 그 차원 구간 안에 붙는다 (docs/lanes/rs-perf2.md 「근사」).
        self.prof.start("root");
        // 정품 A(): T 면 다음 틱에 c.a = true, c.a() (비우기) — /debug start 가 세운 요청
        if self.debug_pending {
            self.debug_pending = false;
            self.prof.tree.clear();
            self.prof.tree.a = true;
        }
        self.prof.start("jobs");
        // ---- isdpack ---- 1.13+ MinecraftServer.b: 맨 앞 "commandFunctions" (vx.d — tick 태그 → load 태그)
        if self.dpack.on {
            self.prof.end_start("commandFunctions");
            crate::datapack::tick(self);
        }
        self.prof.end_start("levels");
        // lo.b(): 거절 검사 → S03 → S02 → 같은 UUID 내보내고 기다리기 (online.rs admit)
        let fresh: Vec<NewConn> = std::iter::from_fn(|| self.incoming.try_recv().ok()).collect();
        for nc in crate::online::admit(self, fresh) {
            // 저장된 차원으로 바로 들어간다 (정품 lx.a(ek, lf): playerdata Dimension 의 세계)
            let d = crate::dim::dim_of_nbt(self.player_data(&nc.name, nc.uuid).as_ref());
            let d = if crate::dim::has_dim(self, d) { d } else { 0 };
            crate::dim::with_dim(self, d, |s| s.join(nc));
        }
        // ---- mods v6 서버 ---- 구독 표 다시 읽기 + TICK_START (모드 틱 앞)
        crate::v5::event::tick_start(self);
        // mods v5: 모드 틱 (예산·트랩 검사 — 넘긴 모드만 내리고 서버는 계속)
        crate::v5::srv::tick(self);
        // ---- isplug ---- 플러그인 스케줄러 (때가 된 작업 → TASK 사건)
        #[cfg(feature = "mods")]
        crate::plugin::tick(self);
        let cmds: Vec<String> = self.shared.commands.lock().map(|mut g| std::mem::take(&mut *g)).unwrap_or_default();
        for c in cmds {
            // ---- isplug ---- 콘솔: /plugins·/plugin · 플러그인 명령 (보낸이 = 콘솔, eid -1)
            #[cfg(feature = "mods")]
            // ---- isplug2 ---- COMMAND 사건(보낸이 콘솔)도 — 플러그인이 막거나 볼 수 있다
            let out = crate::plugin::console_line(self, &c);
            #[cfg(not(feature = "mods"))]
            let out = crate::cmd::run(self, None, &c);
            let name = c.trim_start_matches('/').split_whitespace().next().unwrap_or("").to_ascii_lowercase();
            for l in out {
                if let Ok(mut g) = self.shared.cmd_log.lock() {
                    if let Some(v) = g.as_mut() {
                        v.push((crate::cmd_tr::is_err(&l), crate::cmd_tr::plain(&l)));
                    }
                }
                eprintln!("[isrv] {}", crate::cmd_tr::plain(&l));
                crate::cmd::notify_ops_console(self, &name, &l);
            }
        }
        // LAN 공개로 치트가 켜졌으면 (Handle::set_lan) 들어와 있는 사람 모두에게 권한 사건(24+단계) + 그 권한의 명령 나무를 다시
        // — 정품 1.16.5 IntegratedServer.publishServer 끝의 sendCommands. 안 하면 주인 클라가 op 아닌 나무(12개)를 계속 써서 /gamemode 가 「알 수 없는 명령」
        if self.shared.lan_perm_dirty.swap(false, Ordering::SeqCst) {
            self.resend_perms_all();
        }
        // 시간 (WorldServer.tick: doDaylightCycle 이면 DayTime+1, Time 은 항상)
        self.world.time += 1;
        if self.level.rule_bool("doDaylightCycle") {
            let d = self.level.day_time() + 1;
            self.level.set_time(self.world.time, d);
        } else {
            self.level.set_time(self.world.time, self.level.day_time());
        }
        crate::dim::sync_time(self);
        // 차원마다 (정품 MinecraftServer.B updateTimeLightAndEntities: worldServers 0, -1, 1 순서)
        let world_name = self.world_name();
        for d in crate::dim::ALL {
            if crate::dim::has_dim(self, d) {
                // 정품: profiler.startSection(world.getWorldInfo().getWorldName()) — 세 차원이 같은 이름이라
                // 한 구간에 합쳐진다 (정품도 그렇다)
                self.prof.start(&world_name);
                crate::dim::with_dim(self, d, |s| s.dim_tick());
                self.prof.end();
            }
        }
        self.prof.end_start("connection");
        self.prof.end_start("players");
        // ---- isrv12c ---- 1.12 MinecraftServer.D: players 다음 commandFunctions (nt.e)
        if self.props.ver == crate::ver::SrvVer::V1_12_2 {
            self.prof.end_start("commandFunctions");
            crate::v1122::function::tick(self);
        }
        // ---- isdpack ---- 데이터팩 발전 과제 (tick·location·inventory_changed)
        crate::datapack::tick_players(self);
        self.prof.end_start("tickables");
        self.prof.end();
        // 적재된 청크 수 (메모리 확인용 — docs/lanes/rs-mt.md)
        let n = self.world.chunks.len() + self.dims.parked.iter().map(|s| s.world.chunks.len()).sum::<usize>();
        self.shared.chunks.store(n, Ordering::Relaxed);
        // 포탈·죽음·명령으로 쌓인 차원 옮기기
        crate::dim::apply_moves(self);
        // ---- mods v6 서버 ---- TICK_END (차원 틱·차원 옮기기 뒤, 자동 저장 앞)
        crate::v5::event::tick_end(self);
        // MinecraftServer.tick: 900 틱마다 자동 저장
        if self.tick % 900 == 0 && self.auto_save {
            self.prof.start("save");
            self.save_all();
            self.prof.end();
        }
        self.prof.start("tallying");
        self.prof.end_start("snooper");
        self.prof.end();
        self.prof.end();
        if self.prof.on && self.tick % 200 == 0 {
            self.prof.report(&format!("틱 {} 서버 구간", self.tick));
            self.world.prof.report(&format!("틱 {} 세계 0 구간", self.tick));
            eprintln!(
                "[prof] 장식 세계 접근(누적): get {} set {} ensure {} (새 청크 {})",
                self.world.pop_gets.get(),
                self.world.pop_sets,
                self.world.pop_ensures,
                self.world.pop_created
            );
            let (hits, misses) = self.world.packet_cache_hits();
            let (n, bytes) = self.world.packet_cache_stats();
            eprintln!("[prof] 청크 패킷 캐시: 적중 {hits} 빗나감 {misses}, {n}칸 {:.1} MiB", bytes as f64 / 1048576.0);
            for s in &mut self.dims.parked {
                let d = s.world.dim;
                s.world.prof.report(&format!("틱 {} 차원 {d} 구간", self.tick));
            }
        }
    }

    /// 끼워진 차원 하나의 틱: 그 차원 플레이어 패킷 → 시간 알림 → 세계 → 플레이어 → 엔티티·몹 → 추적 → 포탈 → 끊긴 사람 → 내리기
    pub(super) fn dim_tick(&mut self) {
        // 정품 le.c() WorldServer.tick 의 구간 이름: (차원 이름 아래) timeSync → tick → tracker.
        // isrv 는 패킷·플레이어도 차원 안에서 처리하므로 connection/players 를 이 차원 구간에 붙인다
        // (정품은 root 아래에 있다 — docs/lanes/rs-perf2.md 「근사」).
        self.prof.start("connection");
        let t = crate::prof::Mark::new();
        // mods v5: 확인을 기다리는 사람 (바닐라 클라 거절·시간 초과)
        crate::v5::srv::players_tick(self);
        // 패킷 처리 (정품은 Netty 스레드가 큐에 넣고 서버 틱이 꺼내 처리)
        crate::tick::set_packet_phase(true);
        for i in 0..self.players.len() {
            for _ in 0..1000 {
                if i >= self.players.len() || self.players[i].conn.is_closed() {
                    break;
                }
                let Ok(p) = self.players[i].conn.inbox.try_recv() else { break };
                self.players[i].last_recv_tick = self.tick;
                // isrvsec: 패킷 하나가 패닉해도 서버 스레드(세계 전부)는 살린다 — 정품도 fh.a 로 넘긴 작업의 예외는
                // MinecraftServer 의 h.a(FutureTask) 가 로그만 남기고 틱을 계속 돈다. 상태가 반쯤 바뀌었을 수 있으니 그 사람은 내보낸다
                match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.handle(i, &p))) {
                    Ok(Ok(())) => {}
                    Ok(Err(e)) => eprintln!("[isrv] {} 패킷 0x{:02X} 처리 실패: {e}", self.players[i].name, p.first().copied().unwrap_or(0)),
                    Err(_) => {
                        crate::tick::set_packet_phase(true);
                        if i < self.players.len() {
                            eprintln!("[isrv] {} 패킷 0x{:02X} 처리 중 패닉 — 내보냄", self.players[i].name, p.first().copied().unwrap_or(0));
                            self.players[i].conn.kick("Internal server error");
                        }
                        break;
                    }
                }
            }
        }
        crate::tick::set_packet_phase(false);
        // ---- isrvdragon ---- 패킷 응답(화살 스폰·블록 되돌림·창 칸 …)은 세계 틱을 기다리지 않고 지금 내보낸다.
        // 정품 1.8.9: 받은 패킷은 틱 첫머리(MinecraftServer.B 의 futureTaskQueue)에서 처리하고 NetworkManager.a(ff)
        // 가 그 자리에서 writeAndFlush 한다. 틱 끝에서만 flush 하면 세계 틱 시간만큼 늦는다 (활 놓기→화살 계측: tests/bow_latency.rs)
        for p in &self.players {
            p.conn.flush();
        }
        t.done(&mut self.prof, "tick.packets");
        self.prof.end();
        // 세계 경계 네 변을 이 차원 세계에 반영 (adm.a(pk, aug): 경계 밖 칸 = 배리어)
        self.world.border = Some(self.border.bounds());
        self.prof.start("timeSync");
        if self.tick % 20 == 0 {
            let pkt = self.time_packet();
            self.broadcast(pkt);
        }
        self.prof.end_start("tick");
        let t = crate::prof::Mark::new();
        crate::tick::world_tick(self);
        t.done(&mut self.prof, "tick.world");
        // 이번 틱에 설치(장식 포함)에 쓸 수 있는 시간 — 넘으면 다음 틱에 이어서 (틱이 막히지 않게)
        // ---- isrvscale ---- 예산 = 설정값(기본 45ms) − 이 틱에 이미 쓴 시간 − 지난 틱들의 보내기 뒤 시간(평균), 최소 2ms.
        // 설치 순서는 그대로라 세계 내용은 같고(mt_determinism), 한 틱에 설치하는 청크 수만 줄어 틱이 50ms 를 덜 넘는다.
        let budget = TICK_T.with(|t| {
            let v = t.get();
            let used = v.start.map(|s| s.elapsed().as_secs_f64() * 1000.0).unwrap_or(0.0);
            if self.world.gen_budget_ms >= 1000.0 { self.world.gen_budget_ms } else { (self.world.gen_budget_ms - used - v.post_ms).max(2.0).min(self.world.gen_budget_ms) }
        });
        self.world.begin_gen_budget(budget);
        // 내리기에서 넘긴 저장 압축 결과를 받아 지역 파일에 쓴다 (정품 unloadQueuedChunks 처럼 틱마다 조금씩)
        if let Err(e) = self.world.poll_saves() {
            eprintln!("[isrv] 청크 저장 쓰기 실패: {e}");
        }
        for i in 0..self.players.len() {
            let t = crate::prof::Mark::new();
            crate::tick::player_tick(self, i);
            t.done(&mut self.prof, "tick.player");
            let t = crate::prof::Mark::new();
            self.stream_chunks(i);
            t.done(&mut self.prof, "tick.stream");
        }
        TICK_T.with(|t| {
            let mut v = t.get();
            v.stream_end = Some(Instant::now());
            t.set(v);
        });
        // ---- mods v6 서버 ---- 이번에 읽거나 만들거나 꾸민 청크 (CHUNK_LOAD·CHUNK_POPULATE POST — 꾸밈 뒤 모드 장식 자리)
        crate::v5::event::chunks(self);
        self.prof.end_start("tick");
        let t = crate::prof::Mark::new();
        self.flush_block_changes();
        t.done(&mut self.prof, "tick.blocks");
        let t = crate::prof::Mark::new();
        // ---- raid1165 ---- aag.a: 습격(Raids.tick)은 엔티티 앞
        crate::mob::raid::tick(self);
        crate::entity::tick_entities(self);
        crate::lightning::tick(self);
        t.done(&mut self.prof, "tick.entity");
        let t = crate::prof::Mark::new();
        crate::mob::tick(self);
        // ---- mods v6 서버 ---- 이번 틱에 죽은 몹 ENTITY_DEATH POST
        crate::v5::event::deaths(self);
        // ---- raid1165 ---- 블록 엔티티(벌집)는 엔티티 뒤
        crate::mob::hive::tick(self);
        t.done(&mut self.prof, "tick.mob");
        let t = crate::prof::Mark::new();
        crate::vehicle::tick(self);
        crate::hanging::tick(self);
        crate::armorstand::tick(self);
        // ---- onecmd ---- 일반 탄 쪽 (떨어지는 블록·아이템·수레·거치대) pk.ak / al
        crate::ride::tick(self);
        crate::map::frames_tick(self);
        crate::container::tick(self);
        crate::xp::tick(self);
        t.done(&mut self.prof, "tick.other");
        self.prof.end_start("tracker");
        let t = crate::prof::Mark::new();
        self.track_players();
        t.done(&mut self.prof, "tick.track");
        self.prof.end_start("tick");
        let t = crate::prof::Mark::new();
        crate::dim::tick_here(self);
        t.done(&mut self.prof, "tick.dimhere");
        self.prof.end_start("chunkSource");
        // 끊긴 사람 정리 (NetHandlerPlayServer.onDisconnect → playerLoggedOut)
        let mut i = 0;
        while i < self.players.len() {
            let p = &self.players[i];
            let mut timeout = self.tick.saturating_sub(p.last_recv_tick) > 600;
            // lm.d(): idleTimeout(분) 이고 마지막 패킷에서 그만큼 지났으면 "You have been idle for too long!"
            if !timeout && self.idle_timeout > 0 {
                let idle = self.idle_timeout as u64 * 60 * 20;
                if self.tick.saturating_sub(p.last_recv_tick) > idle {
                    p.conn.kick("You have been idle for too long!");
                    timeout = true;
                }
            }
            if p.conn.is_closed() || timeout {
                if timeout && !p.conn.is_closed() {
                    p.conn.kick("Timed out");
                }
                // ---- lan16 ---- 정품 lm.a(eu): 「이름 lost connection: 사유」 (호스트 기록에 왜 끊겼는지 남게 — 버그 #16 은 이 줄이 없어 원인을 못 가렸다)
                eprintln!("[isrv] {} lost connection: {}", p.name, p.conn.close_reason().unwrap_or_else(|| "End of stream".into()));
                self.leave(i);
            } else {
                i += 1;
            }
        }
        if self.tick % 200 == 0 && self.auto_save {
            // 정품 ld.d() unloadQueuedChunks 는 le.c(disableLevelSaving) 이 켜져 있으면 아무것도 안 한다
            // (/save-off 중에는 청크를 내리지도 저장하지도 않는다) — 그 뜻으로 auto_save 를 본다
            let t = crate::prof::Mark::new();
            let mut keep = HashSet::new();
            let (sx, _, sz) = self.level.spawn();
            // 스폰 청크는 겉세계만 붙잡아 둔다 (WorldProvider.canRespawnHere). 정품 ld.b → adm.c(x,z) isSpawnChunk:
            // 청크 중심(x*16+8) − 스폰 이 x·z 모두 −128..=128 이면 내리지 않는다 (예전 ±2청크 → cmp1030 S6)
            if self.world.dim == 0 {
                for cx in (sx >> 4) - 9..=(sx >> 4) + 9 {
                    for cz in (sz >> 4) - 9..=(sz >> 4) + 9 {
                        if is_spawn_chunk(cx, cz, sx, sz) {
                            keep.insert((cx, cz));
                        }
                    }
                }
            }
            for p in &self.players {
                let (pcx, pcz) = p.chunk();
                // ---- s1165b ---- 보내는 반지름(시야 + chunk_send_extra) 바깥 한 칸까지
                let v = p.view + self.props.ver.chunk_send_extra();
                for cx in pcx - v - 1..=pcx + v + 1 {
                    for cz in pcz - v - 1..=pcz + v + 1 {
                        keep.insert((cx, cz));
                    }
                }
            }
            crate::v7::ride::keep_chunks(self, &mut keep); // ---- v7a ---- 모드 몹 KEEP_CHUNK
            crate::mob::store_all(self);
            crate::container::before_save(self);
            // 아무도 안 보는 청크의 생성 작업도 그만둔다 — 끝난 결과(청크 사본)가 메모리에 쌓이지 않게
            self.world.retain_jobs(&keep);
            if let Err(e) = self.world.unload_except(&keep) {
                eprintln!("[isrv] 청크 내리기 실패: {e}");
            }
            crate::mob::after_unload(self);
            crate::container::after_unload(self);
            t.done(&mut self.prof, "tick.unload");
        }
        // 정품 le.c() 의 chunkSource 구간은 내리기(ld.d())까지다
        self.prof.end();
    }
}
