//! 저장 (le.a(boolean) saveAllWorlds · lx.g() 플레이어 저장)

use super::*;

impl Server {
    /// 모든 차원 저장 + level.dat (정품 saveAllPlayerData + saveAllWorlds).
    /// 청크는 정품처럼 대기열에 넣기만 한다 — NBT 직렬화+zlib 는 워커, 지역 파일 쓰기는 틱마다
    /// [`World::poll_saves`] 가 나눠 한다 (900틱 자동 저장이 틱을 막지 않게 — docs/lanes/rs-perf2.md).
    pub fn save_all(&mut self) {
        self.save_all_inner(false);
    }

    /// 저장을 전부 기다린다 (종료·일시정지·`/save-all flush`·Handle::save).
    /// 정품 `le.n()` → `ld.c()` → `anj.b()` 가 대기열을 디스크로 다 비우는 것과 같은 뜻.
    pub fn save_all_flush(&mut self) {
        self.save_all_inner(true);
    }

    pub(super) fn save_all_inner(&mut self, flush: bool) {
        // ---- EK-08 ---- 모드에게 저장 직전 알림 (모드 저장소 save_stores 보다 앞 — 여기서 쓴 값이 이번 저장에 들어간다)
        crate::v5::event::world_save(self, flush);
        let mut host_nbt = None;
        for d in crate::dim::ALL {
            if crate::dim::has_dim(self, d) {
                if let Some(n) = crate::dim::with_dim(self, d, |s| s.save_here()) {
                    host_nbt = Some(n);
                }
            }
        }
        self.level.set_time(self.world.time, self.level.day_time());
        crate::worldborder::store(&mut self.level, &self.border);
        let t = crate::prof::Mark::new();
        let sb = self.scoreboard.clone();
        // ath.a saveAllData: 바뀐 지도
        crate::map::save(&self.level.dir);
        if let Err(e) = crate::scoreboard::save(&self.level.dir, &sb) {
            eprintln!("[isrv] 점수판 저장 실패: {e}");
        }
        if let Err(e) = self.level.save(host_nbt) {
            eprintln!("[isrv] level.dat 저장 실패: {e}");
        }
        // ---- mods v6 컨테이너 ---- 모드 키-값 저장소 (mc_store, <세계>/gesshoku-store/)
        #[cfg(feature = "mods")]
        if let Some(r) = self.v5.as_mut().and_then(|v| v.runner.as_mut()) {
            r.save_stores();
        }
        // ---- sbwengine ---- 엔티티에 붙은 모드 상자 (<세계>/gesshoku-store/<모드>.entinv)
        crate::v5::entinv::save(&self.level.dir);
        t.done(&mut self.prof, "save.level");
        if flush {
            // ---- isrvscale ---- 플레이어 파일 쓰기까지 다 끝내고 돌아온다
            crate::fileio::wait();
            for d in crate::dim::ALL {
                if crate::dim::has_dim(self, d) {
                    crate::dim::with_dim(self, d, |s| {
                        if let Err(e) = s.world.flush_saves() {
                            eprintln!("[isrv] 청크 저장 마무리 실패 (차원 {d}): {e}");
                        }
                    });
                }
            }
        }
        self.shared.saves.fetch_add(1, Ordering::SeqCst);
    }

    /// 지금 끼워진 차원의 플레이어·청크 저장. 주인 NBT 가 이 차원에 있으면 돌려준다
    pub(super) fn save_here(&mut self) -> Option<crate::nbt::Compound> {
        let dim = self.world.dim;
        // ---- itemalias ---- 저장(자동 저장·끌 때)에도 별칭 합계를 내보낸다 (1200 틱 주기 전에 꺼져도 남게)
        crate::v5::srv::alias_log(self);
        // ---- raid1165 ---- data/raids*.dat
        crate::mob::raid::save(self);
        let mut host_nbt = None;
        let tp = crate::prof::Mark::new();
        for p in &self.players {
            let mut n = p.save_nbt(dim);
            // 정품 pk.e(dn): 타고 있으면 "Riding" = 탈것 NBT (플레이어는 playerdata 에 저장된다)
            n.remove("Riding");
            if let Some(t) = p.vehicle.and_then(crate::vehicle::node_for) {
                n.set("Riding", crate::nbt::Tag::Compound(t));
            }
            // ---- isrvscale ---- 값은 지금 떠 두고 gzip·기록은 쓰기 스레드가 (fileio.rs — 넣은 순서대로, flush 저장은 끝까지 기다림)
            if self.host.as_deref() == Some(p.name.as_str()) {
                host_nbt = Some(n.clone());
            }
            self.level.save_player_async(p.uuid, n);
            crate::stats::save_async(&self.level.dir, p.uuid, &p.stats, &p.explored);
            crate::v1122::advance::save(&self.level.dir, p); // ---- isrv12 ----
        }
        tp.done(&mut self.prof, "save.players");
        let t = crate::prof::Mark::new();
        crate::mob::store_all(self);
        crate::village::save(self);
        crate::container::before_save(self);
        t.done(&mut self.prof, "save.extra");
        let t = crate::prof::Mark::new();
        if let Err(e) = self.world.save(true) {
            eprintln!("[isrv] 청크 저장 실패 (차원 {dim}): {e}");
        }
        t.done(&mut self.prof, "save.chunks");
        let t = crate::prof::Mark::new();
        crate::mob::after_store(self);
        t.done(&mut self.prof, "save.after");
        host_nbt
    }

    /// 저장된 플레이어 NBT (playerdata, 없으면 주인은 level.dat Player)
    pub(super) fn player_data(&self, name: &str, uuid: u128) -> Option<crate::nbt::Compound> {
        // isrvsec: level.dat Player 는 통합 서버 주인 몫 (lx.a(lf): 이름이 S() 와 같을 때만). 전용 서버에서 첫 사람이 가져가지 않게
        if self.props.dedicated {
            return self.level.load_player(uuid);
        }
        self.level.load_player(uuid).or_else(|| if self.host.as_deref() == Some(name) || crate::dim::total_players(self) == 0 && self.host.is_none() { self.level.host_player().cloned() } else { None })
    }
}
