//! 바깥(클라 쪽 통합 서버 주인·전용 서버 main)이 서버 스레드를 다루는 손잡이

use super::*;

impl Handle {
    /// 진짜 일시정지: 틱 0. 풀려도 따라잡지 않는다
    pub fn set_paused(&self, on: bool) {
        self.shared.paused.store(on, Ordering::SeqCst);
    }
    pub fn paused(&self) -> bool {
        self.shared.paused.load(Ordering::SeqCst)
    }
    /// IntegratedServer.shareToLAN (bpo.a(adp.a, boolean)): ap().a(gameType) · ap().c(cheats)
    pub fn set_lan(&self, mode: i32, cheats: bool) {
        if let Ok(mut g) = self.shared.lan.lock() {
            *g = Some((mode, cheats));
        }
        // 1.16.5 IntegratedServer.publishServer: setAllowCheatsForAllPlayers 뒤 주인 setPermissionLevel + 모두에게 Commands.sendCommands
        self.shared.lan_perm_dirty.store(true, Ordering::SeqCst);
    }
    /// ---- lanmods ---- LAN 공개 중 들어오는 사람에게 보낼 모드 정책 (`None` = 안 보냄 → 클라는 승인 모드만).
    /// 서버 설정 `v6.policy` 가 있으면 그쪽이 이긴다 ([`crate::v6::join_policy`]). [`Handle::set_lan`] 보다 먼저 부를 것
    pub fn set_lan_policy(&self, p: Option<crate::v6::Policy>) {
        if let Ok(mut g) = self.shared.lan_policy.lock() {
            *g = p;
        }
    }
    /// 서버 콘솔 명령 (앞의 / 없이)
    pub fn command(&self, c: &str) {
        if let Ok(mut g) = self.shared.commands.lock() {
            g.push(c.to_string());
        }
    }
    pub fn ticks(&self) -> u64 {
        self.shared.ticks.load(Ordering::SeqCst)
    }
    /// ---- benchsys ---- 콘솔 명령 결과를 모은다 (벤치 장면 짓기가 실패 줄을 센다)
    pub fn capture_commands(&self, on: bool) {
        if let Ok(mut g) = self.shared.cmd_log.lock() {
            *g = on.then(Vec::new);
        }
    }
    /// ---- benchsys ---- 모은 결과 (오류 줄인가, 글) 를 가져간다
    pub fn take_command_log(&self) -> Vec<(bool, String)> {
        self.shared.cmd_log.lock().ok().and_then(|mut g| g.as_mut().map(std::mem::take)).unwrap_or_default()
    }
    pub fn saves(&self) -> u64 {
        self.shared.saves.load(Ordering::SeqCst)
    }
    /// (최장 틱 ms, 평균 틱 ms, 표본 수) — docs/lanes/rs-mt.md 성능 측정
    pub fn tick_stats(&self) -> (f64, f64, u64) {
        let max = self.shared.tick_us_max.load(Ordering::SeqCst) as f64 / 1000.0;
        let sum = self.shared.tick_us_sum.load(Ordering::SeqCst) as f64 / 1000.0;
        let n = self.shared.tick_us_n.load(Ordering::SeqCst);
        (max, if n == 0 { 0.0 } else { sum / n as f64 }, n)
    }
    /// 지금 적재된 청크 수 (모든 차원) — 메모리 확인용
    pub fn chunks(&self) -> usize {
        self.shared.chunks.load(Ordering::Relaxed)
    }
    /// 틱 길이 누적을 0 으로 (측정 구간 시작)
    pub fn reset_tick_stats(&self) {
        self.shared.tick_us_max.store(0, Ordering::SeqCst);
        self.shared.tick_us_sum.store(0, Ordering::SeqCst);
        self.shared.tick_us_n.store(0, Ordering::SeqCst);
    }
    /// 저장을 요청하고 끝날 때까지 기다린다 (일시정지 중이어도 저장한다)
    pub fn save(&self) {
        let before = self.saves();
        self.shared.save_req.store(true, Ordering::SeqCst);
        let until = Instant::now() + Duration::from_secs(30);
        while self.saves() == before && Instant::now() < until && self.thread.as_ref().is_some_and(|t| !t.is_finished()) {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    pub fn running(&self) -> bool {
        self.thread.as_ref().is_some_and(|t| !t.is_finished())
    }
    /// 저장 후 멈춤 (MinecraftServer.stopServer)
    pub fn stop(mut self) {
        self.stop_inner();
    }
    pub(super) fn stop_inner(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        self.info.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl std::fmt::Debug for Handle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "isrv::Handle(port {})", self.port)
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        self.stop_inner();
    }
}
