//! 놀이 패킷 (lm NetHandlerPlayServer): 패킷 갈래·채팅·움직임

use super::*;

impl Server {
    pub(crate) fn handle(&mut self, i: usize, pkt: &[u8]) -> io::Result<()> {
        let mut b = Buf::new(pkt);
        let id = b.varint()?;
        match id {
            0x00 => {
                let k = b.varint()?;
                if self.players[i].keepalive.is_some_and(|(want, _)| want == k) {
                    self.players[i].keepalive = None;
                }
            }
            0x01 => {
                // ---- s1122 ---- 1.12.2 la 는 256 자 (1.8.9 ie 100)
                let msg = b.string(self.props.ver.chat_max())?;
                self.on_chat(i, &msg);
            }
            0x02 => {
                let target = b.varint()?;
                let action = b.varint()?;
                if action == 2 {
                    // lm.a(in) INTERACT_AT: pk.a(wn, aui) — 갑옷 거치대만 쓴다 (나머지는 false 라 클라가 INTERACT 를 따로 보냄)
                    let (_hx, hy, _hz) = (b.f32()?, b.f32()?, b.f32()?);
                    // lm.a(in): 거리·시야 검사가 세 동작 모두 앞에 (reach.rs) — ---- v7a ---- 모드 사건(INTERACT_ENTITY action 2)까지 tick.rs 에서
                    crate::tick::use_entity_at(self, i, target, hy);
                    return Ok(());
                }
                crate::tick::use_entity(self, i, target, action);
            }
            0x03 => {
                let og = b.bool()?;
                self.on_move(i, None, None, og);
            }
            0x04 => {
                let (x, y, z) = (b.f64()?, b.f64()?, b.f64()?);
                let og = b.bool()?;
                self.players[i].stance17 = stance17(&mut b);
                self.on_move(i, Some((x, y, z)), None, og);
            }
            0x05 => {
                let (yaw, pitch) = (b.f32()?, b.f32()?);
                let og = b.bool()?;
                self.on_move(i, None, Some((yaw, pitch)), og);
            }
            0x06 => {
                let (x, y, z) = (b.f64()?, b.f64()?, b.f64()?);
                let (yaw, pitch) = (b.f32()?, b.f32()?);
                let og = b.bool()?;
                self.players[i].stance17 = stance17(&mut b);
                self.on_move(i, Some((x, y, z)), Some((yaw, pitch)), og);
            }
            0x07 => {
                let status = b.u8()?;
                let (x, y, z) = b.pos()?;
                let face = b.u8()?;
                crate::tick::dig(self, i, status, x, y, z, face);
            }
            0x08 => {
                let (x, y, z) = b.pos()?;
                let face = b.u8()?;
                let _item = b.slot()?;
                let cur = ((b.u8()? as f32) / 16.0, (b.u8()? as f32) / 16.0, (b.u8()? as f32) / 16.0);
                crate::tick::place(self, i, x, y, z, face, cur);
            }
            0x09 => {
                let s = b.i16()?;
                if (0..9).contains(&s) {
                    self.players[i].inv.held = s as usize;
                    // ---- s1122 ---- 1.12.2 vp.cv: 쓰는 손의 물건이 그대로면 계속 (보조손 방패는 칸을 바꿔도 안 풀린다)
                    if !self.players[i].v12.using_off {
                        self.players[i].using = None;
                    }
                }
            }
            0x0A => {
                // ---- s1122 ---- oq.a(ub) swingArm → ds() 쿨다운 초기화
                if crate::v1122::combat::on(self) {
                    crate::v1122::combat::on_swing(self, i);
                }
                let mut o = Out::id(0x0B);
                o.varint(self.players[i].eid).u8(0);
                // lm.a(ip) → lf.bw() → le.s().a(pk, ff) 보는 사람에게 (ptrack)
                crate::ptrack::send_watchers(self, i, o);
            }
            0x0B => {
                let _eid = b.varint()?;
                let action = b.varint()?;
                let arg = b.varint()?;
                let p = &mut self.players[i];
                match action {
                    0 => p.sneaking = true,
                    1 => p.sneaking = false,
                    // lm case c: 침대에서 나오기 a(false, true, true)
                    2 => crate::sleep::wake(self, i, false, true, true),
                    // lm case d/e: b.d(true/false) = pr.d(boolean) setSprinting — 달리기 속도 수정자 (attr_sync)
                    3 => crate::attr_sync::set_sprinting(self, i, true),
                    4 => crate::attr_sync::set_sprinting(self, i, false),
                    // 5 = 말 점프 세기 (tp.v(int)), 6 = 말 인벤토리 열기 (tp.g — 탄 말일 때만)
                    5 => crate::mob::more2::jump_power(self, i, arg),
                    6 => {
                        // lm.a(is) case g: 탄 말이면 tp.g(player) → S2D "EntityHorse"
                        if let Some(v) = self.players[i].vehicle {
                            if self.mobs.list.iter().any(|m| m.eid == v && m.kind == crate::mob::Kind::Horse) {
                                crate::container::open_horse(self, i, v);
                            }
                        }
                    }
                    _ => {}
                }
            }
            0x0D => {
                let w = b.u8()?;
                crate::container::on_close(self, i, w);
            }
            0x0E => {
                let window = b.u8()?;
                let slot = b.i16()?;
                let button = b.u8()?;
                let action = b.i16()?;
                let mode = b.u8()?;
                let claimed = b.slot()?;
                crate::container::on_click(self, i, window, slot, button, action, mode, claimed);
            }
            0x0F => {
                let window = b.u8()?;
                let action = b.i16()?;
                let accepted = b.bool()?;
                crate::container::on_confirm(self, i, window, action, accepted);
            }
            0x10 => {
                let slot = b.i16()?;
                let item = b.slot()?;
                // lm.a(iq): 크리에이티브만. 1..=44 칸 설정, -1 이면 던지기
                if !self.players[i].creative() {
                    return Ok(());
                }
                // ---- 버전 사슬 ---- 1.7.10 nh.a(jm): 그 버전 adb 에 없는 아이템이면 1.7 클라는 애초에 못 보내지만, 들어오면 같은 무효로
                let ver = self.props.ver;
                // isrvsec lm.a(iw) 767: `zx.i() >= 0` (손상값) 도 본다 — 예전엔 빠져 있었다
                let valid = item.as_ref().is_none_or(|it| it.id > 0 && it.damage >= 0 && it.count > 0 && it.count <= 64 && crate::block::item(it.id as i32).is_some() && ver.has_item(it.id as i32, it.damage as i32));
                // ---- isrv12 ---- 1.12 pa.a(lw): 칸 1..=45 (45 = 왼손), 손상값 ≥ 0 && 개수 ≤ 64
                let top = if ver.v19() { 46 } else { 45 };
                if (1..top).contains(&slot) && valid && self.players[i].inv.slot_mut(slot as usize).is_some() {
                    *self.players[i].inv.slot_mut(slot as usize).unwrap() = item;
                } else if slot < 0 && valid && self.players[i].drop_spam < 200 {
                    // isrvsec lm.a(iw) 777-779: `this.m < 200` 일 때만, 버릴 때마다 m += 20 (틱마다 −1) — 아이템 엔티티 폭탄 막기
                    self.players[i].drop_spam += 20;
                    if let Some(it) = item {
                        crate::entity::drop_from_player(self, i, it, false);
                    }
                }
                crate::container::after_creative(self, i);
            }
            0x11 => {
                let window = b.u8()?;
                let ench = b.i8()?;
                // ---- rtmb 버튼 ---- 모드 창 단추 (C11 를 같은 길로)
                if !crate::container::v5_button(self, i, window, ench) && !crate::container::flat::cutter_button(self, i, window, ench) && !crate::container::flat::lectern_button(self, i, window, ench) && !crate::container::flat::loom_button(self, i, window, ench) {
                    crate::container::enchant::on_enchant(self, i, window, ench);
                }
            }
            0x17 => {
                let channel = b.string(20)?;
                let data = b.rest().to_vec();
                // ---- mods v6 서버 ---- mc_net (gesshoku:net)
                if crate::v5::event::on_net(self, i, &channel, &data) {
                    return Ok(());
                }
                if crate::v5::srv::on_plugin(self, i, &channel, &data) {
                    return Ok(());
                }
                if channel == "MC|AdvCdm" {
                    crate::commandblock::on_plugin(self, i, &channel, &data);
                } else if channel == "MC|TrSel" {
                    crate::trade::on_plugin(self, i, &channel, &data);
                } else if channel == "MC|Struct" && crate::v1122::blocks::on() {
                    // ---- fix12s-struct ---- 1.12 구조물 블록 창 (pa "MC|Struct")
                    crate::v1122::structblock::on_plugin(self, i, &data);
                } else if channel == "MC|Beacon" {
                    crate::beacon::on_plugin(self, i, &data);
                } else if channel == crate::v1165::rbook::CHANNEL {
                    // ---- sp1165b ---- 1.16.5 tc·td (조합법 책 설정·본 조합법)
                    crate::v1165::rbook::on_plugin(self, i, &data);
                } else {
                    crate::container::anvil::on_plugin(self, i, &channel, &data);
                }
            }
            0x12 => {
                let (x, y, z) = b.pos()?;
                let mut lines = Vec::new();
                for _ in 0..4 {
                    lines.push(b.string(384)?);
                }
                crate::tile::update_sign(self, i, x, y, z, lines);
            }
            0x13 => {
                let flags = b.u8()?;
                let p = &mut self.players[i];
                p.flying = flags & 2 != 0 && p.may_fly();
            }
            0x14 => {
                let text = b.string(32767)?;
                #[allow(unused_mut)]
                let mut list = crate::cmd::complete(self, i, &text);
                // ---- mods v6 서버 ---- 모드 명령 이름·인수 완성
                crate::v5::event::complete(self, i, &text, &mut list);
                let mut o = Out::id(0x3A);
                o.varint(list.len() as i32);
                for s in list {
                    o.string(&s);
                }
                self.players[i].conn.send(o);
            }
            0x15 => {
                let _locale = b.string(16)?;
                let vd = b.i8()? as i32;
                // lq: 채팅 표시(byte)·채팅 색(bool)·스킨 레이어(unsigned byte)
                let chat = b.i8()?;
                let _colors = b.i8()?;
                // isrvsec lf.a(lq): wn.b 채팅 표시 (숨김이면 채팅을 못 보낸다)
                self.players[i].chat_mode = chat;
                let parts = b.i8()? as u8;
                // lh.a(lq): this.H().b(10, (byte) e) — 바뀌면 DataWatcher 가 본인·주변에 S1C
                if self.players[i].skin_parts != parts {
                    self.players[i].skin_parts = parts;
                    let mut m = Out::id(0x1C);
                    m.varint(self.players[i].eid).u8(10).i8(parts as i8).u8(0x7F);
                    self.broadcast(m);
                }
                if self.props.ver == crate::ver::SrvVer::V1_16_5 {
                    // ---- s1165b ---- 1.16.5 전용 서버는 클라 시야를 안 본다 (aah.a(sg) updateOptions 에 시야 없음, ChunkMap 은 서버 시야만).
                    // 통합 서버는 IntegratedServer.b(): max(2, 클라 renderDistance − 1) 로 PlayerList.a(int) → ClientboundSetChunkCacheRadius
                    if !self.props.dedicated {
                        let nv = (vd - 1).max(2).min(32);
                        if self.players[i].view != nv {
                            self.players[i].view = nv;
                            let mut o = Out::id(0x41);
                            o.varint(nv);
                            self.players[i].conn.send(crate::v1165::wire::raw16(o));
                        }
                    }
                    return Ok(());
                }
                // 통합 서버는 클라 시야 거리를 따른다 (bpo: renderDistanceChunks)
                self.players[i].view = vd.clamp(2, 32).min(self.view.max(vd.clamp(2, 32)));
            }
            0x16 => {
                let action = b.varint()?;
                // ---- s1165b ---- 1.16.5 sf REQUEST_STATS → acu.a(aah) sendStats: ot AwardStats (1.16 번호)
                if action == 1 && self.props.ver == crate::ver::SrvVer::V1_16_5 {
                    let o = crate::v1165::stats::packet(&self.players[i].stats);
                    self.players[i].conn.send(crate::v1165::wire::raw16(o));
                }
                if action == 0 && self.players[i].dead && !crate::dim::on_client_respawn(self, i) {
                    crate::tick::respawn(self, i);
                }
                // lm.a(ii) case c OPEN_INVENTORY_ACHIEVEMENT
                if action == 2 {
                    crate::achievement::trigger(self, i, "openInventory");
                }
            }
            0x0C => {
                // C0C SteerVehicle (lf.a(float, float, boolean, boolean))
                let (side, forward) = (b.f32()?, b.f32()?);
                let flags = b.u8()?;
                crate::mob::more2::steer(self, i, side, forward, flags & 1 != 0, flags & 2 != 0);
            }
            0x18 => {
                // C18 Spectate (lm.a(iz)): 관전자만, UUID 의 엔티티로 옮긴다
                let u = ((b.i64()? as u64 as u128) << 64) | b.i64()? as u64 as u128;
                spectate(self, i, u);
            }
            0x19 => {}
            // ---- s1122 ---- 1.12.2 와이어 확장 (v1122::wire::ext)
            crate::v1122::wire::ext::SWAP_HANDS if crate::v1122::combat::on(self) => crate::v1122::hand::swap(self, i),
            crate::v1122::wire::ext::SWING_OFFHAND if crate::v1122::combat::on(self) => crate::v1122::hand::swing_offhand(self, i),
            crate::v1122::wire::ext::USE_OFFHAND if crate::v1122::combat::on(self) => crate::v1122::hand::use_offhand(self, i),
            crate::v1122::wire::ext::ELYTRA if crate::v1122::combat::on(self) => crate::v1122::elytra::start(self, i),
            crate::v1122::wire::ext::VEHICLE_MOVE if crate::v1122::combat::on(self) => {
                let (x, y, z) = (b.f64()?, b.f64()?, b.f64()?);
                let (yaw, pitch) = (b.f32()?, b.f32()?);
                crate::v1122::boat::vehicle_move(self, i, x, y, z, yaw, pitch)
            }
            crate::v1122::wire::ext::STEER_BOAT if crate::v1122::combat::on(self) => {
                let (l, r) = (b.bool()?, b.bool()?);
                crate::v1122::boat::paddle(self, i, l, r)
            }
            crate::v1122::wire::ext::ADV_TAB if crate::v1122::combat::on(self) => {
                let act = b.varint()?;
                let tab = if act == 0 { Some(b.string(32767)?) } else { None };
                crate::v1122::advance::seen(self, i, act, tab)
            }
            crate::v1122::wire::ext::USE_OFFHAND_BLOCK if crate::v1122::combat::on(self) => crate::v1122::hand::use_offhand_block(self, i, b.rest()),
            crate::v1122::wire::ext::PLACE_RECIPE if crate::v1122::combat::on(self) => crate::container::recipe12::place(self, i, b.rest()),
            crate::v1122::wire::ext::RECIPE_INFO if crate::v1122::combat::on(self) => crate::v1122::recipe::info(self, i, b.rest()),
            crate::v1122::wire::ext::USE_OFFHAND_ENTITY if crate::v1122::combat::on(self) => crate::v1122::hand::use_offhand_entity(self, i, b.rest()),
            crate::v1122::wire::ext::CONFIRM_TELEPORT if crate::v1122::combat::on(self) => {
                let tp_id = b.varint()?;
                crate::v1122::combat::confirm_teleport(self, i, tp_id);
            }
            crate::v1122::wire::ext::STOP_HORSE_JUMP if crate::v1122::combat::on(self) => crate::mob::more2::stop_jump(self, i),
            _ => {}
        }
        Ok(())
    }

    pub(super) fn on_chat(&mut self, i: usize, msg: &str) {
        // isrvsec lm.a(ie) 548-576: 채팅 숨김(wn.b.c)이면 chat.cannotSend (빨강)
        if self.players[i].chat_mode == 2 {
            crate::cmd::send_json(self, i, r#"{"translate":"chat.cannotSend","color":"red"}"#);
            return;
        }
        // StringUtils.normalizeSpace: 앞뒤 공백을 지우고 안쪽 공백 줄을 하나로
        let norm = msg.split_whitespace().collect::<Vec<_>>().join(" ");
        let msg = norm.as_str();
        // f.a(char) isAllowedCharacter: § (167)·제어 문자(< ' ')·DEL(127) 이면 "Illegal characters in chat" 로 끊는다
        // (예전엔 검사 없이 퍼뜨려 § 서식·줄바꿈을 남의 채팅에 넣을 수 있었다)
        if msg.chars().any(|c| c == '\u{a7}' || c < ' ' || c == '\u{7f}') {
            self.players[i].conn.kick("Illegal characters in chat");
            return;
        }
        self.on_chat_line(i, msg);
        // lm.a(ie) 573-576: 처리한 뒤 l += 20; 200 넘고 op 아니면 disconnect.spam (명령도 센다)
        if i < self.players.len() {
            self.players[i].chat_spam += 20;
            if self.players[i].chat_spam > 200 && !self.is_op(i) {
                self.players[i].conn.kick_json(&crate::proto::translate_json("disconnect.spam", &[]));
            }
        }
    }

    pub(super) fn on_chat_line(&mut self, i: usize, msg: &str) {
        if msg.is_empty() {
            return;
        }
        if let Some(c) = msg.strip_prefix('/') {
            // ---- mods v6 서버 ---- COMMAND PRE (막으면 아무것도 안 함) · 모드 명령
            if crate::v5::event::on_command(self, i, c) {
                return;
            }
            let out = crate::cmd::run(self, Some(i), c);
            let ok = !crate::cmd::failed(&out);
            let feedback = self.level.rule_bool("sendCommandFeedback");
            let name = c.split_whitespace().next().unwrap_or("").to_ascii_lowercase();
            for l in out {
                // 번역 키 줄은 정품 bd.a(flag&1)·j.a(예외) 규칙대로 (cmd_tr)
                if crate::cmd_tr::to_sender(&l, feedback, ok) && i < self.players.len() {
                    crate::cmd::send_json(self, i, &crate::cmd_tr::component(&l));
                }
                // bd.a: 성공 메시지는 다른 op 에게도 (회색 기울임 [이름: 메시지])
                if ok && i < self.players.len() {
                    crate::cmd::notify_ops(self, Some(i), &name, &l);
                }
            }
            return;
        }
        let name = self.players[i].name.clone();
        // ---- mods v6 서버 ---- CHAT PRE (막으면 안 퍼뜨림 — 정품 서버 플러그인이 AsyncPlayerChatEvent 를 막은 것과 같음, 글 고치기)
        let mut msg = msg.to_string();
        if crate::v5::event::wants(self, crate::v5::event::kind::CHAT, crate::v5::event::PRE) {
            let eid = self.players[i].eid;
            let ev = crate::v5::event::Event::pre(crate::v5::event::kind::CHAT, vec![eid as f64]).with_data(msg.clone()).muts(0, true, false);
            let (stop, ev) = crate::v5::event::pre(self, ev);
            if stop || i >= self.players.len() {
                return;
            }
            msg = ev.text();
        }
        eprintln!("[isrv] <{name}> {msg}");
        self.chat_all_json(&serde_json::json!({"translate": "chat.type.text", "with": [name, msg]}).to_string());
        if crate::v5::event::wants(self, crate::v5::event::kind::CHAT, crate::v5::event::POST) && i < self.players.len() {
            let eid = self.players[i].eid;
            crate::v5::event::fire(self, crate::v5::event::Event::post(crate::v5::event::kind::CHAT, vec![eid as f64]).with_data(msg));
        }
    }

    /// lm.a(ip) processPlayer: 순간이동 확인 전에는 위치를 무시, 너무 빠른 이동은 되돌림. 낙하 거리·허기는 tick.rs
    /// 참이면 킥했다
    pub(crate) fn float_check(&mut self, i: usize) -> bool {
        let p = &self.players[i];
        let b = p.bb().grow(0.0625f32 as f64, 0.0625f32 as f64, 0.0625f32 as f64);
        let (x0, x1) = (b.min.x.floor() as i32, b.max.x.floor() as i32);
        let (y0, y1) = ((b.min.y - 0.55).floor() as i32, b.max.y.floor() as i32);
        let (z0, z1) = (b.min.z.floor() as i32, b.max.z.floor() as i32);
        let t = crate::mob::blocks::table();
        let near = self.props.allow_flight
            || p.may_fly()
            // ---- s1122 ---- pa.a(lk) 1.12: 공중부양(vb.y) 중·겉날개 활공(cP) 이면 떠 있음 세지 않음. 1.8.9 서버엔 둘 다 없다
            || (crate::ver::current().v19() && (p.v12.fall_flying || crate::potion::amplifier(p.eid, 25).is_some()))
            || (x0..=x1).any(|x| (y0..=y1).any(|y| (z0..=z1).any(|z| (0..256).contains(&y) && t.info(self.world.get(x, y, z)).mat != crate::mob::blocks::MAT_AIR)));
        let p = &mut self.players[i];
        if near {
            p.float_ticks = 0;
            return false;
        }
        p.float_ticks += 1;
        if p.float_ticks > 80 {
            eprintln!("[isrv] {} was kicked for floating too long!", p.name);
            p.conn.kick("Flying is not enabled on this server");
            return true;
        }
        false
    }

    pub(super) fn on_move(&mut self, i: usize, pos: Option<(f64, f64, f64)>, look: Option<(f32, f32)>, on_ground: bool) {
        // isrvsec lm.b(ip)·lm.a(ip) 104-107: 다섯 값 중 하나라도 NaN·무한이면 맨 먼저 "Invalid move packet received"
        // (예전엔 자리만 보고 yaw/pitch NaN 은 그대로 받아 다른 사람에게 퍼뜨렸다)
        let bad = pos.is_some_and(|(x, y, z)| !x.is_finite() || !y.is_finite() || !z.is_finite()) || look.is_some_and(|(a, b)| !a.is_finite() || !b.is_finite());
        if bad {
            self.players[i].conn.kick("Invalid move packet received");
            return;
        }
        // 180-182: `if (hasPos && y == -999.0) hasPos = false`
        let pos = pos.filter(|&(_, y, _)| y != -999.0);
        if self.players[i].dead {
            return;
        }
        // lm.a(ip) → lf.l() 208-213: 체력·허기가 바뀌었으면 여기서 S06 (피해 직후가 아니라 다음 이동 패킷 — tick::hurt_ex 참고)
        self.send_health(i);
        // wn.bF() 점프 통계: 땅에서 떠오르는 순간 (정품은 클라 입력에서만 jump() 가 불린다 — 근사)
        if self.players[i].on_ground && !on_ground && pos.is_some_and(|(_, y, _)| y > self.players[i].y) {
            self.add_stat(i, "stat.jump", 1);
        }
        let p = &mut self.players[i];
        // 말을 타고 있으면 위치는 말이 정한다 (정품 lf.m: ridingEntity != null 이면 이동 패킷 무시)
        if let Some(v) = p.vehicle {
            if let Some((yaw, pitch)) = look {
                p.yaw = yaw;
                p.pitch = pitch.clamp(-90.0, 90.0);
            }
            // ---- c1102 ---- lm.a(ip) 탄 갈래 끝 `this.b.m.ai = true` (lm.java:154): 탈것 추적을 이번 틱에 앞당긴다
            crate::vehicle::with(|s| {
                if let Some(c) = s.carts.iter_mut().find(|c| c.eid == v) {
                    c.airborne = true;
                }
                if let Some(b) = s.boats.iter_mut().find(|b| b.eid == v) {
                    b.airborne = true;
                }
            });
            // ---- c1102 ---- 탄 갈래도 lm.java:140 에서 this.b.l() → pr.bL: 옆의 다른 수레를 민다 (자기 수레는 뺌)
            let (peid, px, py, pz) = (p.eid, p.x, p.y, p.z);
            let _ = crate::minecart::player_push_carts(peid, px, py, pz);
            // 탄 채로 기본 틱 (보트로 물속 익사·용암 등)
            crate::player_phys::riding_tick(self, i);
            return;
        }
        if let Some((tx, ty, tz)) = p.teleport_pending {
            match pos {
                // 정품: 받은 y 와 보낸 y 가 0.01 안이면 확인으로 친다
                Some((_, y, _)) if (y - ty).abs() < 0.01 => {
                    p.teleport_pending = None;
                    p.x = tx;
                    p.y = ty;
                    p.z = tz;
                }
                _ => return,
            }
            if let Some((yaw, pitch)) = look {
                p.yaw = yaw;
                p.pitch = pitch;
            }
            return;
        }
        // lm.a(ip) 167: 자는 중이면 l() 만 돌리고 자리·방향은 그대로
        if p.sleeping {
            crate::player_phys::on_move_packet(self, i, (0.0, 0.0, 0.0));
            return;
        }
        // ---- 1.7.10 ---- nh.a(je): 안 탔고·안 자고·자리가 있으면 stance − minY 가 1.65 초과 또는 0.1 미만이면
        // c("Illegal stance") 로 내쫓는다 (자리 범위 3.2E7 검사보다 먼저). NaN(−999 꼴) 은 검사 없음
        if let Some(d) = p.stance17.take() {
            if d > 1.65 || d < 0.1 {
                eprintln!("[isrv] {} had an illegal stance: {}", p.name, crate::cmd::jnum(d));
                p.conn.kick("Illegal stance");
                return;
            }
        }
        if let Some((yaw, pitch)) = look {
            p.yaw = yaw;
            p.pitch = pitch.clamp(-90.0, 90.0);
        }
        // lm.a(ip) 186-193: 자리가 있으면 |x|·|z| > 3.0E7 이면 "Illegal position" (moveEntity 전에)
        if pos.is_some_and(|(x, _, z)| x.abs() > 3.0e7 || z.abs() > 3.0e7) {
            p.conn.kick("Illegal position");
            return;
        }
        // lm.a(ip): this.b.l() (서버 쪽 한 틱 물리 → 속도) → 「moved too quickly」 → 클라 차이만큼 moveEntity
        let delta = match pos {
            Some((x, y, z)) => (x - p.x, y - p.y, z - p.z),
            None => (0.0, 0.0, 0.0),
        };
        // 215: `d2 − 속도² > 100 && (!T() || !S().equals(이름))` — 비켜 가는 것은 통합 서버 주인뿐 (예전엔 크리에이티브·관전이면
        // 검사가 없어 한 패킷에 수백만 칸을 옮겨 청크 생성·충돌 계산 폭탄을 만들 수 있었다)
        // ---- s1122 ---- 1.12.2 pa.a(lk) 326-327: 겉날개로 나는 중(cP)이면 한계 300
        let limit = if p.v12.fall_flying { 300.0 } else { 100.0 };
        // ---- fix12s-core ---- 326줄 `!규칙 disableElytraMovementCheck || !cP()` — 규칙이 켜졌고 활공 중이면 검사 없음 (audit712 #32)
        let skip = crate::ver::current().v19() && p.v12.fall_flying && self.level.rule_bool("disableElytraMovementCheck");
        let host = self.integrated_host().is_some_and(|h| h == self.players[i].name);
        let moved = crate::player_phys::on_move_checked(self, i, delta, (pos.is_some() && !host && !skip).then_some(limit));
        if let crate::player_phys::Moved::TooQuick(dx, dy, dz) = moved {
            eprintln!("[isrv] {} moved too quickly! {},{},{} ({}, {}, {})", self.players[i].name, crate::cmd::jnum(dx), crate::cmd::jnum(dy), crate::cmd::jnum(dz), crate::cmd::jnum(dx), crate::cmd::jnum(dy), crate::cmd::jnum(dz));
            self.teleport(i, None);
            return;
        }
        let p = &mut self.players[i];
        if let Some((x, y, z)) = pos {
            let (dx, dy, dz) = (x - p.x, y - p.y, z - p.z);
            // 관전(관전자는 moveEntity 를 안 돌림)은 몸통 자리 대신 그대로. 큰 이동을 물리 없이 받는 사람(통합 서버 주인)도 마찬가지
            if let crate::player_phys::Moved::To(m) = moved {
                // 254-259: moveEntity 뒤 자리와 받은 자리가 (세로는 늘 0 으로 지움) 0.0625 넘게 다르면 「moved wrongly」
                let (ex, ez) = (x - m.x, z - m.z);
                let wrongly = ex * ex + ez * ez > 0.0625 && !p.sleeping && !p.creative();
                if wrongly {
                    eprintln!("[isrv] {} moved wrongly!", p.name);
                }
                // 263-271: (noClip 아님) 옛 자리에서 0.0625 줄인 상자가 비었는데 (wrongly 이거나 새 자리 상자가 막혔으면) 되돌린다 — 벽 통과 막기
                if !p.spectator() && !p.sleeping {
                    let old = p.bb().grow(-0.0625, -0.0625, -0.0625);
                    let new = old.offset(dx, dy, dz);
                    let mut v = Vec::new();
                    crate::mob::blocks::colliding_boxes(&self.world, &old, &mut v);
                    let free0 = v.is_empty();
                    if free0 {
                        crate::mob::blocks::colliding_boxes(&self.world, &new, &mut v);
                        if wrongly || !v.is_empty() {
                            self.teleport(i, None);
                            return;
                        }
                    }
                }
            }
            // ---- mods v6 서버 ---- MOVE PRE: 막으면 바로 위 「moved too quickly」 와 같은 정품 거절 (지금 자리로 S08)
            if crate::v5::event::on_move(self, i, (x, y, z)) {
                self.teleport(i, None);
                return;
            }
            let p = &mut self.players[i];
            let was_ground = p.on_ground;
            p.x = x;
            p.y = y;
            p.z = z;
            crate::tick::moved(self, i, dx, dy, dz, was_ground, on_ground);
        }
        self.players[i].on_ground = on_ground;
        // lm.a(ip) 277-286: 서버 allow-flight·비행 능력(wl.c)이 없으면, 0.0625 넓히고 아래로 0.55 늘린 상자에 공기 아닌 블록이 하나도
        // 없을 때마다 g++ (dy 는 바로 앞에서 늘 0 으로 지워져 `dy >= −0.03125` 가 늘 참) — 80 넘으면 킥
        if self.float_check(i) {
            return;
        }
        // 포탈 세기·닿기 (lm.a(ip): lf.l() → moveEntity 충돌) — rs-dim
        crate::portal::player_moved(self, i);
    }
}
