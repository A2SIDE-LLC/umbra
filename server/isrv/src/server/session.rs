//! 들어오기 / 나가기 (ServerConfigurationManager.initializeConnectionToPlayer) · 순간이동 · 게임 모드

use super::*;

impl Server {
    pub(super) fn join(&mut self, nc: NewConn) {
        let eid = self.next_eid;
        self.next_eid += 1;
        let mut p = Player::new(eid, nc.name.clone(), nc.uuid, nc.conn);
        // lf.bQ = 60 (접속 무적)
        p.spawn_invuln = 60;
        p.properties = nc.properties;
        p.ip = nc.ip;
        p.stats = crate::stats::load(&self.level.dir, nc.uuid);
        p.explored = crate::stats::load_progress(&self.level.dir, nc.uuid, crate::stats::EXPLORE);
        p.view = self.view;
        p.last_recv_tick = self.tick;
        // ---- s1122 ---- 1.12.2 agi ContainerPlayer (보조손 칸 45). NBT 읽기 전에 켜야 Slot 150 을 읽는다
        p.inv.v12 = crate::v1122::combat::on(self);
        let default_mode = self.level.game_type();
        let data = self.player_data(&nc.name, nc.uuid);
        // 정품 lx.a(kk, lf) 98-104: playerdata 에 "Riding" 이 있으면 그 탈것을 만들어 태운다
        let riding = data.as_ref().and_then(|d| d.compound("Riding")).cloned();
        match data {
            Some(d) => {
                p.load_nbt(&d, default_mode);
                // lf.a(dn): playerGameType 이 있고 force-gamemode(MinecraftServer.ax) 면 서버 기본(ko.m() = gamemode) 으로
                if self.props.force_gamemode && d.has("playerGameType") {
                    p.mode = self.props.gamemode.map(|g| g as i32).unwrap_or(default_mode);
                }
            }
            None => {
                p.mode = default_mode;
                // ---- fix12s-core ---- 1.9 이후 서버는 규칙 spawnRadius 로 흩뿌림 (v1122::spawn12), 1.8.9 는 스폰 칸 그대로
                let (x, y, z) = crate::v1122::spawn12::spawn_pos(self);
                p.x = x;
                p.y = y;
                p.z = z;
            }
        }
        // lx.a(lf, lf=null, adm): LAN 으로 연 뒤엔 저장된 모드보다 고른 모드(lx.s)가 먼저
        if let Some((mode, _)) = self.lan() {
            p.mode = mode;
        }
        // 고르지 않은 위치(빈 공간 아래로 떨어짐)는 정품도 그대로 둔다
        let o = &p.conn;
        // S01 Join Game
        let mut j = Out::id(0x01);
        let hc = if self.level.hardcore() { 8 } else { 0 };
        j.i32(eid).u8(p.mode as u8 | hc).i8(self.world.dim as i8).u8(self.level.difficulty()).u8(self.info.max_players.min(255) as u8).string(&level_type(&self.level.generator())).bool(self.level.rule_bool("reducedDebugInfo"));
        o.send(j);
        // S3F MC|Brand
        let mut b = Out::id(0x3F);
        b.string("MC|Brand");
        b.string("Umbra");
        o.send(b);
        let mut d = Out::id(0x41);
        d.u8(self.level.difficulty());
        o.send(d);
        let (sx, sy, sz) = self.level.spawn();
        let mut s = Out::id(0x05);
        s.pos(sx, sy, sz);
        o.send(s);
        o.send(abilities_packet(&p));
        let mut h = Out::id(0x09);
        h.i8(p.inv.held as i8);
        o.send(h);
        // ---- isrv12 ---- np 생성 (oq.bY): 1.12 서버만 발전 과제 파일을 읽는다
        if self.props.ver == crate::ver::SrvVer::V1_12_2 {
            p.adv12 = crate::v1122::advance::load(self, p.uuid);
            // ---- isrv12c ---- oq.a(fy) recipeBook 읽기 → pl: 들고 있는 칸(kb) 다음 qm.a(oq) 처음 보내기 (사이의 점수판·통계는 isrv 가 뒤에 보냄 — 순서 차이)
            p.rbook = crate::v1122::recipe::Book::from_nbt(p.extra.compound("recipeBook"));
            o.send(crate::v1122::wire::raw12(p.rbook.init_packet()));
        }
        // ---- sp1165b ---- aah.a(md) recipeBook 읽기 → PlayerList.placeNewPlayer: adv.a(aah) INIT (wire 가 접속 묶음 0x35 자리로 놓음)
        if self.props.ver == crate::ver::SrvVer::V1_16_5 {
            p.rbook16 = crate::v1165::rbook::Book16::from_nbt(p.extra.compound("recipeBook"));
            o.send(crate::v1165::wire::raw16(p.rbook16.init_packet()));
        }
        self.players.push(p);
        let i = self.players.len() - 1;
        self.info.online.store(crate::dim::total_players(self), Ordering::Relaxed);
        // 플레이어 목록: 새 사람 → 모두(모든 차원), 기존 사람들 → 새 사람
        // 정품 lx.java:79-86: 입장 메시지(sendChatMsg)는 playerLoggedIn(목록에 넣기·S38) **앞** — 들어온 사람 자신은
        // 아직 목록에 없어 이 메시지를 못 받는다 (cmp1030 S7). joined 를 켜기 전에 보낸다.
        self.chat_all_json(&serde_json::json!({"translate": "multiplayer.player.joined", "with": [self.players[i].name], "color": "yellow"}).to_string());
        let add = player_list_add(&self.players[i]);
        self.players[i].joined = true;
        self.broadcast_all(add);
        let me = self.players[i].uuid;
        for q in crate::dim::all_players(self) {
            if q.uuid != me {
                self.players[i].conn.send(player_list_add(q));
            }
        }
        let tp = self.time_packet();
        self.players[i].conn.send(tp);
        // ---- isflat ---- 1.16.5: 석재 절단 조합법 (DeclareRecipes)
        crate::flat::send_recipes(self, i);
        // ---- iscmd2 ---- acu.a(aah, aag) … sendPlayerPermissionLevel: 권한 사건 + 그 권한으로 거른 명령 나무 (wire 가 접속 묶음 순서로 다시 놓는다)
        crate::cmd13::declare::send_perm(self, i);
        // lx.b(lf, le): 그 세계에 비가 오면 S2B 1 + 7 + 8
        for r in crate::weather::join_packets(self) {
            self.players[i].conn.send(r);
        }
        self.teleport(i, None);
        // lx.a(ek, lf) 89-91: MinecraftServer.ab() (resource-pack) 가 있으면 lf.a(url, hash) → S48
        if !self.props.resource_pack.is_empty() {
            let mut o = Out::id(0x48);
            o.string(&self.props.resource_pack).string(&self.props.resource_pack_hash);
            self.players[i].conn.send(o);
        }
        self.send_inventory(i);
        self.send_health(i);
        self.send_xp(i);
        self.players[i].sent_equip = equipment(&self.players[i]);
        self.players[i].sent_offhand = self.players[i].inv.offhand.clone();
        // ---- isrvscale ---- la.a(pk) lf: 트래커 항목을 만들고 범위·청크 규칙으로 서로 보이기 (ptrack.rs)
        crate::ptrack::add(self, i);
        crate::entity::send_all_to(self, i);
        crate::vehicle::send_all_to(self, i);
        crate::hanging::send_all_to(self, i);
        crate::armorstand::send_all_to(self, i);
        crate::potion::send_all_to(self, i);
        crate::bow::send_all_to(self, i);
        crate::fishing::send_all_to(self, i);
        crate::tnt::send_all_to(self, i);
        crate::xp::send_all_to(self, i);
        crate::scoreboard::send_all_to(self, i);
        crate::stats::send_all(self, i);
        self.players[i].stat_pos = (self.players[i].x, self.players[i].y, self.players[i].z);
        crate::worldborder::send_to(self, i);
        // S12: 1.8.9 는 접속 때 op 레벨 S1A(24~28)를 보내지 않는다 (1.9 기능)
        // 정품 lx.a: playerdata 의 Riding 탈것을 세계에 넣고 플레이어를 태운다
        if let Some(rd) = riding {
            if crate::vehicle::is_tag(&crate::nbt::Tag::Compound(rd.clone())) {
                if let Some(v) = crate::vehicle::load_tag(self, &rd) {
                    crate::vehicle::mount_player(self, i, v);
                }
            }
        }
        // mods v5: 등록표·모드 목록 (청크보다 먼저 — 확인이 끝날 때까지 청크를 안 보낸다)
        // ---- mods v6 정책 ---- 접속 정책 (v5 Hello·청크보다 먼저)
        crate::v6::on_join(self, i);
        crate::v5::srv::on_join(self, i);
        let eid = self.players[i].eid;
        crate::end::forget_player(self, eid);
        // ---- mods v6 서버 ---- JOIN (정품 lx.c(lf) playerLoggedIn 끝 — 알림만)
        if crate::v5::event::wants(self, crate::v5::event::kind::JOIN, crate::v5::event::POST) {
            let name = self.players[i].name.clone();
            crate::v5::event::fire(self, crate::v5::event::Event::post(crate::v5::event::kind::JOIN, vec![eid as f64]).with_data(name));
        }
        eprintln!("[isrv] {} 들어옴 (eid {eid}, {:.1},{:.1},{:.1})", self.players[i].name, self.players[i].x, self.players[i].y, self.players[i].z);
    }

    pub(super) fn leave(&mut self, i: usize) {
        // ---- mods v6 서버 ---- QUIT (정품 lx.e(lf) playerLoggedOut 앞 — 플레이어가 아직 목록에 있다, 알림만)
        let eid = self.players[i].eid;
        if crate::v5::event::wants(self, crate::v5::event::kind::QUIT, crate::v5::event::POST) {
            let name = self.players[i].name.clone();
            crate::v5::event::fire(self, crate::v5::event::Event::post(crate::v5::event::kind::QUIT, vec![eid as f64]).with_data(name));
        }
        crate::v5::event::forget_player(self, eid);
        crate::container::on_leave(self, i);
        // 정품 lx.e: 나갈 때 탄 탈것을 세계에서 뺀다. 수레·보트는 playerdata 의 "Riding" 으로 남는다.
        // 말은 청크에 그대로 두고 기수만 뗀다 (지금은 말의 Riding 을 playerdata 에 안 쓴다 — 남은 차이).
        let riding = self.players[i].vehicle.and_then(crate::vehicle::node_for);
        if let Some(v) = self.players[i].vehicle {
            crate::vehicle::take_ridden(self, v);
            if let Some(mi) = self.mobs.list.iter().position(|m| m.eid == v) {
                crate::mob::more2::dismount_horse(self, mi, false);
                crate::mob::pig::dismount(self, mi);
            }
        }
        // ---- isrvscale ---- la.b(pk): 보던 사람에게 S13, 남들 항목에서 빼기
        crate::ptrack::remove(self, i);
        let p = self.players.remove(i);
        let mut n = p.save_nbt(self.world.dim);
        n.remove("Riding");
        if let Some(t) = riding {
            n.set("Riding", crate::nbt::Tag::Compound(t));
        }
        let _ = self.level.save_player(p.uuid, &n);
        crate::v1122::advance::save(&self.level.dir, &p); // ---- isrv12 ----
        if self.host.as_deref() == Some(p.name.as_str()) {
            self.level.data.set("Player", crate::nbt::Tag::Compound(n));
        }
        self.info.online.store(crate::dim::total_players(self), Ordering::Relaxed);
        let mut rm = Out::id(0x38);
        rm.varint(4).varint(1).uuid(p.uuid);
        self.broadcast_all(rm);
        self.chat_all_json(&serde_json::json!({"translate": "multiplayer.player.left", "with": [p.name], "color": "yellow"}).to_string());
        // 나간 사람이 시켜 둔 청크 생성은 그만둔다 (정품 lc.d(lf) → lf.f 에서 빼기)
        let mut keep = HashSet::new();
        for q in &self.players {
            keep.extend(q.req_list.iter().copied());
        }
        self.world.retain_jobs(&keep);
        eprintln!("[isrv] {} 나감", p.name);
    }

    /// S08 (절대 좌표). pos None = 지금 자리
    pub fn teleport(&mut self, i: usize, pos: Option<(f64, f64, f64, f32, f32)>) {
        let p = &mut self.players[i];
        if let Some((x, y, z, yaw, pitch)) = pos {
            p.x = x;
            p.y = y;
            p.z = z;
            p.yaw = yaw;
            p.pitch = pitch;
        }
        p.fall = 0.0;
        p.teleport_pending = Some((p.x, p.y, p.z));
        p.v12.tp_id = p.v12.tp_id.wrapping_add(1);
        let mut o = Out::id(0x08);
        o.f64(p.x).f64(p.y).f64(p.z).f32(p.yaw).f32(p.pitch).i8(0);
        p.conn.send(o);
    }

    /// 게임 모드 바꾸기 (lf.a(adp.a) setGameType): S2B 3 + 능력
    pub fn set_mode(&mut self, i: usize, mode: i32) {
        let p = &mut self.players[i];
        p.mode = mode;
        if !p.may_fly() {
            p.flying = false;
        }
        let mut o = Out::id(0x2B);
        o.u8(3).f32(mode as f32);
        p.conn.send(o);
        let a = abilities_packet(p);
        p.conn.send(a);
        let mut l = Out::id(0x38);
        l.varint(1).varint(1).uuid(p.uuid).varint(mode);
        self.broadcast_all(l);
    }
}
