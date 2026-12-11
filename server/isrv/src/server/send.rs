//! 보내기 도우미: 방송·채팅·인벤토리·체력·경험치·블록 한 칸

use super::*;

impl Server {
    pub fn time_packet(&self) -> Out {
        let mut o = Out::id(0x03);
        let day = self.level.day_time();
        // S03: doDaylightCycle 이 꺼져 있으면 음수 (클라가 시간을 안 흘림)
        o.i64(self.world.time).i64(if self.level.rule_bool("doDaylightCycle") { day } else { -day.max(1) });
        o
    }

    /// ---- isrvscale ---- 본문은 한 번만 (Arc 로 나눠 줌 — conn::Msg::Shared)
    pub fn broadcast(&self, o: Out) {
        let body = std::sync::Arc::new(o.0);
        for p in &self.players {
            if p.joined {
                p.conn.send_shared(&body);
            }
        }
    }

    pub fn broadcast_except(&self, skip: usize, o: &Out) {
        let mut body: Option<std::sync::Arc<Vec<u8>>> = None;
        for (i, p) in self.players.iter().enumerate() {
            if i != skip && p.joined {
                p.conn.send_shared(body.get_or_insert_with(|| std::sync::Arc::new(o.0.clone())));
            }
        }
    }

    pub fn chat(&self, i: usize, msg: &str) {
        let mut o = Out::id(0x02);
        // ---- iscmd2 ---- addChatMessage = 시스템(1)
        o.string(&proto::chat_json(msg)).i8(1);
        self.players[i].conn.send(o);
    }

    pub fn chat_all_json(&self, json: &str) {
        let mut o = Out::id(0x02);
        // ---- iscmd2 ---- 1.8 lx.a(eu, boolean) sendChatMsgImpl: 플레이어 말(lm 채팅, false)만 0, lx.a(eu) sendChatMsg(/say·/me·들어옴·죽음·업적)는 1.
        // 1.12 PlayerList 도 같다 (SYSTEM/CHAT, 난독 이름 미확인). 정품 1.8.9·1.12.2 서버 봇 대조 (/say·/me 위치 1)
        let player_chat = json.starts_with(r#"{"translate":"chat.type.text""#);
        o.string(json).i8(if player_chat { 0 } else { 1 });
        self.broadcast_all(o);
    }

    /// 모든 차원 플레이어에게 (채팅·플레이어 목록 — rs-dim)
    pub fn broadcast_all(&self, o: Out) {
        for p in crate::dim::all_players(self) {
            if p.joined {
                p.conn.send_raw(o.0.clone());
            }
        }
    }

    pub fn send_inventory(&self, i: usize) {
        let p = &self.players[i];
        let w = p.inv.window();
        let mut o = Out::id(0x30);
        o.u8(0).i16(w.len() as i16);
        for s in &w {
            o.slot(s.as_ref());
        }
        p.conn.send(o);
        let mut c = Out::id(0x2F);
        c.i8(-1).i16(-1).slot(p.inv.cursor.as_ref());
        p.conn.send(c);
    }

    pub fn send_slot(&self, i: usize, slot: i16) {
        let p = &self.players[i];
        let mut o = Out::id(0x2F);
        o.i8(0).i16(slot).slot(p.inv.slot(slot as usize));
        p.conn.send(o);
    }

    pub fn send_health(&mut self, i: usize) {
        let p = &mut self.players[i];
        let cur = (p.health, p.food, p.saturation);
        if p.sent_health == Some(cur) {
            return;
        }
        p.sent_health = Some(cur);
        let mut o = Out::id(0x06);
        o.f32(p.health).varint(p.food).f32(p.saturation);
        p.conn.send(o);
    }

    pub fn send_xp(&self, i: usize) {
        let p = &self.players[i];
        let mut o = Out::id(0x1F);
        o.f32(p.xp_bar).varint(p.xp_level).varint(p.xp_total);
        p.conn.send(o);
    }

    /// 칸 하나를 이 플레이어에게 다시 알려 줌 (거절된 부수기/놓기 되돌리기)
    pub fn send_block(&self, i: usize, x: i32, y: i32, z: i32) {
        let mut o = Out::id(0x23);
        o.pos(x, y, z).varint(self.world.wire_state(x, y, z));
        self.players[i].conn.send(o);
    }
}
