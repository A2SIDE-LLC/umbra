//! 통계 (lf.a(mw, int) addStat / mv ServerStatisticsManager)

use super::*;

impl Server {
    /// lf.a(mw, int): 통계를 amount 만큼 올리고, 같은 기준(stat id)의 점수판 목표를 같이 올린 뒤
    /// (lf.java 603-613) 업적이면 바로 S37, 아니면 300틱마다 모아 보낸다 (mv.a).
    pub fn add_stat(&mut self, i: usize, stat: &str, amount: i32) {
        if amount == 0 || i >= self.players.len() {
            return;
        }
        let name = self.players[i].name.clone();
        let (before, after) = crate::stats::add(&mut self.players[i].stats, stat, amount);
        for o in crate::scoreboard::objectives_with(&self.scoreboard, stat) {
            crate::scoreboard::bump(self, &name, &o, amount);
        }
        self.stat_changed(i, stat, before, after);
    }

    /// lf.a(mw): 값을 그대로 맞춘다 (정품은 0 으로만 쓴다 — 업적 되돌리기)
    pub fn set_stat(&mut self, i: usize, stat: &str, value: i32) {
        if i >= self.players.len() {
            return;
        }
        let name = self.players[i].name.clone();
        let before = crate::stats::get(&self.players[i].stats, stat);
        self.players[i].stats.insert(stat.to_string(), value);
        for o in crate::scoreboard::objectives_with(&self.scoreboard, stat) {
            crate::scoreboard::set_value(self, &name, &o, value);
        }
        self.stat_changed(i, stat, before, value);
    }

    /// mv.a: 업적이면 0↔양수 변화에 채팅 알림 + 바로 전송, 아니면 바뀐 것만 모아 둔다
    pub(super) fn stat_changed(&mut self, i: usize, stat: &str, before: i32, after: i32) {
        self.players[i].stat_dirty.insert(stat.to_string());
        if !stat.starts_with("achievement.") {
            return;
        }
        // mv.a 59·66: MinecraftServer.aB() (announce-player-achievements) 일 때만 알림
        let announce = self.props.announce_achievements;
        if announce && before == 0 && after > 0 {
            // fb("chat.type.achievement", wn.f_(), mw.j())
            let (who, disp) = (crate::cmd_tr::player_display(self, i), crate::stats::component(stat));
            self.chat_all_json(&serde_json::json!({"translate": "chat.type.achievement", "with": [who, disp]}).to_string());
        } else if announce && before > 0 && after == 0 {
            let (who, disp) = (crate::cmd_tr::player_display(self, i), crate::stats::component(stat));
            self.chat_all_json(&serde_json::json!({"translate": "chat.type.achievement.taken", "with": [who, disp]}).to_string());
        }
        self.flush_stats(i);
    }

    /// S37 Statistics: 아직 안 보낸 통계들 (fr.b: 개수 → (이름, 값))
    pub fn flush_stats(&mut self, i: usize) {
        if i >= self.players.len() || self.players[i].stat_dirty.is_empty() {
            return;
        }
        let dirty: Vec<String> = self.players[i].stat_dirty.iter().cloned().collect();
        self.players[i].stat_dirty.clear();
        let mut o = Out::id(0x37);
        o.varint(dirty.len() as i32);
        for k in dirty {
            o.string(&k).varint(self.players[i].stats.get(&k).copied().unwrap_or(0));
        }
        self.players[i].conn.send(o);
    }
}
