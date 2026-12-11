//! 서버 정보 조회: 이름·난수·운영자·LAN 공유·포트·인증

use super::*;

impl Server {
    /// 정품 `le.P().k()` WorldInfo.getWorldName — 프로파일러 구간 이름으로 쓴다
    pub fn world_name(&self) -> String {
        let n = self.level.data.str("LevelName");
        if n.is_empty() {
            self.level.dir.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "world".into())
        } else {
            n.to_string()
        }
    }

    pub fn rand(&mut self) -> u64 {        // xorshift — 정품 Random 과 같을 필요는 없는 곳(스폰 흩뿌리기, 아이템 튀기)에만
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        self.rng
    }

    pub fn randf(&mut self) -> f32 {
        (self.rand() >> 40) as f32 / (1u64 << 24) as f32
    }

    pub fn is_op(&self, i: usize) -> bool {
        // lx.h(GameProfile) canSendCommands: ops.d(p) || (T() 싱글 && d[0].P().v() allowCommands && S() 주인.equalsIgnoreCase(이름)) || lx.t (LAN 치트 허용)
        // isrvsec: ops.d(p) 는 UserList 키 = GameProfile (online-mode 면 UUID). 예전엔 이름만 보아 online-mode 에서도
        // op 이름을 가진 다른 계정(이름 바꾼 뒤 그 이름을 가져간 사람)이 op 가 됐다 — perm::op_of (rs-online 의 ban·whitelist 와 같은 규칙)
        let p = &self.players[i];
        self.perms.op_of(p.uuid, &p.name, self.online_mode()).is_some()
            // T() 싱글(통합 서버)일 때만 주인 — 전용 서버(props.dedicated)는 주인 이름이 op 가 아니다 (오프라인 공개 서버에서 그 이름으로 들어오면 op 4 였다)
            || (self.level.data.boolean("allowCommands") && self.integrated_host().is_some_and(|h| h.eq_ignore_ascii_case(&p.name)))
            || self.lan().is_some_and(|(_, c)| c)
    }

    /// MinecraftServer.T() isSinglePlayer 일 때의 주인 이름 (S() getServerOwner). 전용 서버면 None
    pub fn integrated_host(&self) -> Option<&str> {
        if self.props.dedicated {
            None
        } else {
            self.host.as_deref()
        }
    }

    /// 모든 차원의 들어와 있는 사람에게 권한 사건 + 명령 나무를 다시 (PlayerList.sendPlayerPermissionLevel — LAN 공개 뒤)
    pub(crate) fn resend_perms_all(&mut self) {
        let mut dims = vec![self.world.dim];
        dims.extend(self.dims.parked.iter().map(|s| s.world.dim));
        for d in dims {
            crate::dim::with_dim(self, d, |s| {
                for i in 0..s.players.len() {
                    if s.players[i].joined {
                        crate::cmd13::declare::send_perm(s, i);
                    }
                }
            });
        }
    }

    pub(crate) fn lan(&self) -> Option<(i32, bool)> {
        self.shared.lan.lock().ok().and_then(|g| *g)
    }

    /// ---- lanmods ---- LAN 공개 중 보낼 모드 정책 ([`Handle::set_lan_policy`])
    pub(crate) fn lan_policy(&self) -> Option<crate::v6::Policy> {
        self.shared.lan_policy.lock().ok().and_then(|g| g.clone())
    }

    /// ---- lanmods ---- 시험: 포트를 안 열고 LAN 공개 상태·정책만 둔다 (`Handle::set_lan`·`set_lan_policy` 와 같은 칸)
    #[cfg(test)]
    pub(crate) fn test_lan(&self, lan: Option<(i32, bool)>, policy: Option<crate::v6::Policy>) {
        *self.shared.lan.lock().unwrap() = lan;
        *self.shared.lan_policy.lock().unwrap() = policy;
    }

    /// bpo.a(adp.a, boolean) shareToLAN: LAN 포트를 새로 열어(로컬 서버로 넘김) bpr(ThreadLanServerPing)을
    /// 1.5초마다 돌린다. 1.8.9 에는 UPnP 가 없다 — bpo.java 249-269 는 nj.a() 로 포트를 고르고
    /// LanServerPinger(bpr) 만 띄운다. 성공하면 그 포트, 이미 공개 중이면 그대로 그 포트.
    pub fn share_lan(&self, mode: i32, cheats: bool) -> Option<u16> {
        let first = if let Ok(mut g) = self.shared.lan.lock() {
            let first = g.is_none();
            *g = Some((mode, cheats));
            self.shared.lan_perm_dirty.store(true, Ordering::SeqCst);
            first
        } else {
            return None;
        };
        if !first {
            return self.shared.lan_port.load(Ordering::SeqCst).into();
        }
        // nj.a(): 새 포트를 열어 본다. 실패하면 25564 (bpo: i <= 0 이면 25564)
        let listener = std::net::TcpListener::bind(("0.0.0.0", 0)).or_else(|_| std::net::TcpListener::bind(("0.0.0.0", 25564))).ok()?;
        let port = listener.local_addr().ok()?.port();
        self.shared.lan_port.store(port, Ordering::SeqCst);
        let target = self.port();
        let shared = self.shared.clone();
        // bpo: LAN 포트로 들어온 연결을 로컬 서버 포트로 넘긴다
        std::thread::spawn(move || {
            let _ = listener.set_nonblocking(true);
            while !shared.stop.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((a, _)) => {
                        let Ok(b) = std::net::TcpStream::connect(("127.0.0.1", target)) else { continue };
                        // ---- lan16 ---- 반쯤 닫기 중계 + 받은 소켓 막힘 모드 (Windows 비차단 상속) — conn.rs splice
                        crate::conn::splice(a, b);
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(50)),
                }
            }
        });
        // bpr.run: "[MOTD]…[/MOTD][AD]포트[/AD]" 를 224.0.2.60:4445 로 1.5초마다
        let name = self.level.data.str("LevelName").to_string();
        let motd = match self.host_name() {
            Some(h) => format!("{h} - {name}"),
            None => name,
        };
        let payload = format!("[MOTD]{motd}[/MOTD][AD]{port}[/AD]");
        let shared = self.shared.clone();
        std::thread::spawn(move || {
            let Ok(socket) = std::net::UdpSocket::bind(("0.0.0.0", 0)) else { return };
            while !shared.stop.load(Ordering::SeqCst) {
                if socket.send_to(payload.as_bytes(), ("224.0.2.60", 4445)).is_err() {
                    break;
                }
                let t = Instant::now();
                while t.elapsed() < Duration::from_millis(1500) && !shared.stop.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(50));
                }
            }
        });
        Some(port)
    }

    pub fn port(&self) -> u16 {
        self.info.port.load(Ordering::SeqCst)
    }

    pub fn host_name(&self) -> Option<&str> {
        self.host.as_deref()
    }

    /// online-mode 인가 (rs-online)
    pub fn online_mode(&self) -> bool {
        self.info.auth.is_some()
    }

    pub(crate) fn auth(&self) -> Option<&crate::online::Auth> {
        self.info.auth.as_deref()
    }

    pub fn max_players(&self) -> usize {
        self.info.max_players
    }
}
