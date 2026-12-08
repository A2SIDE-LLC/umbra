//! ---- s1122 ---- 1.12.2 보스 막대 (ik SPacketUpdateBossInfo 1.12 0x0C). 1.8.9 서버는 이 길로 오지 않는다.
//!
//! 1.12 클라는 엔티티 메타로 보스 막대를 그리지 않는다 (1.8.9 는 이름·체력 메타로 그림) — 서버가 따로 보내야 보인다.
//!
//! - om BossInfoServer: 플레이어 모음 h · 보임 j(처음 참). 값이 바뀔 때만, 보일 때만 모두에게 보낸다
//!   - a(oq) 넣기 → ADD(그 사람) · b(oq) 빼기 → REMOVE(그 사람) · d(boolean) 보임 바뀜 → 모두에게 ADD/REMOVE
//!   - a(float) → UPDATE_PCT · a(hh) → UPDATE_NAME (색·모양·깃발 setter 는 위더·드래곤이 만든 뒤 안 부름)
//! - tt BossInfo: UUID = rk.a() 무작위 · pct 처음 1.0
//! - ik 몸: UUID · varint 동작(a ADD, b REMOVE, c PCT, d NAME, e STYLE, f FLAGS)
//!   ADD = 글(json) f32 varint색 varint모양 u8깃발. 깃발 j(): darkenSky 1 · playEndMusic 2 · createFog **도 2** (정품 그대로)
//! - abx EntityWither: `new om(i_(), tt.a.f 보라, tt.b.a PROGRESS).a(true)` (하늘 어둡게)
//!   - b(oq)/c(oq) addTrackingPlayer/removeTrackingPlayer → 넣기/빼기 (isrv 몹 추적기 watchers 를 따른다)
//!   - M() updateAITasks 끝: a(cd()/cj()) — 살아 있을 때만 (죽는 동안은 마지막 값 그대로)
//!   - 이름 붙임 c(String) · NBT 읽기 → a(i_())
//! - ayr DragonFightManager: `new om(new hp("entity.EnderDragon.name"), tt.a.a 분홍, tt.b.a).b(true).c(true)`
//!   - b() 매 틱: d(!k 드래곤 죽음) · ++j >= 20 이면 j(): 엔드에서 살아 있고 (0,128,0) 192 칸 안 플레이어 넣고 나머지 빼기
//!   - b(abd) 드래곤 살아 있는 틱·죽는 틱마다 a(cd()/cj()) · a(abd) 죽음 끝(bH 200): a(0) · d(false)

use std::cell::RefCell;
use std::collections::HashMap;

use crate::proto::Out;
use crate::server::Server;

/// ik.a 동작
const ADD: i32 = 0;
const REMOVE: i32 = 1;
const PCT: i32 = 2;
const NAME: i32 = 3;
/// tt.a 색: a 분홍 · f 보라
const PINK: i32 = 0;
const PURPLE: i32 = 5;
/// tt.b.a PROGRESS
const PROGRESS: i32 = 0;
/// ug/abd 드래곤 최대 체력 (abd.bM: a(SharedMonsterAttributes.a).a(200.0))
const DRAGON_MAX: f32 = 200.0;

/// om 하나
#[derive(Clone, Debug)]
pub struct Info {
    pub uuid: u128,
    pub name: String,
    pub pct: f32,
    color: i32,
    overlay: i32,
    darken: bool,
    music: bool,
    fog: bool,
    /// om.h (보낼 플레이어 eid)
    pub players: Vec<i32>,
    /// om.j
    pub visible: bool,
}

/// 보낼 곳: (플레이어 eid, 패킷)
type Send<'a> = &'a mut dyn FnMut(i32, Out);

impl Info {
    fn new(name: String, color: i32, overlay: i32) -> Info {
        Info { uuid: random_uuid(), name, pct: 1.0, color, overlay, darken: false, music: false, fog: false, players: Vec::new(), visible: true }
    }

    /// ik.j() 깃발 바이트 — createFog 도 2 (정품 1.12.2 그대로, 클라도 & 2 로 읽음)
    fn flags(&self) -> u8 {
        let mut f = 0;
        if self.darken {
            f |= 1;
        }
        if self.music {
            f |= 2;
        }
        if self.fog {
            f |= 2;
        }
        f
    }

    /// ik.b(gy) 쓰기
    pub fn packet(&self, action: i32) -> Out {
        let mut o = Out::id(0x0C);
        o.uuid(self.uuid).varint(action);
        match action {
            ADD => {
                o.string(&self.name).f32(self.pct).varint(self.color).varint(self.overlay).u8(self.flags());
            }
            PCT => {
                o.f32(self.pct);
            }
            NAME => {
                o.string(&self.name);
            }
            _ => {}
        }
        o
    }

    /// om.a(ik.a): 보일 때만 모두에게
    fn broadcast(&self, action: i32, send: Send) {
        if self.visible {
            for &p in &self.players {
                send(p, self.packet(action));
            }
        }
    }

    /// om.a(oq)
    pub fn add(&mut self, eid: i32, send: Send) {
        if !self.players.contains(&eid) {
            self.players.push(eid);
            if self.visible {
                send(eid, self.packet(ADD));
            }
        }
    }

    /// om.b(oq)
    pub fn remove(&mut self, eid: i32, send: Send) {
        if let Some(k) = self.players.iter().position(|&p| p == eid) {
            self.players.remove(k);
            if self.visible {
                send(eid, self.packet(REMOVE));
            }
        }
    }

    /// om.a(float)
    pub fn set_pct(&mut self, v: f32, send: Send) {
        if v != self.pct {
            self.pct = v;
            self.broadcast(PCT, send);
        }
    }

    /// om.a(hh)
    pub fn set_name(&mut self, name: String, send: Send) {
        if name != self.name {
            self.name = name;
            self.broadcast(NAME, send);
        }
    }

    /// om.d(boolean)
    pub fn set_visible(&mut self, v: bool, send: Send) {
        if v != self.visible {
            self.visible = v;
            let a = if v { ADD } else { REMOVE };
            for &p in &self.players {
                send(p, self.packet(a));
            }
        }
    }

    /// 모음을 `now` 로 맞춘다: 새로 든 사람 넣기, 빠진 사람 빼기 (추적기 b(oq)/c(oq) 순서)
    fn sync_players(&mut self, now: &[i32], send: Send) {
        let gone: Vec<i32> = self.players.iter().copied().filter(|p| !now.contains(p)).collect();
        for p in gone {
            self.remove(p, send);
        }
        for &p in now {
            self.add(p, send);
        }
    }
}

/// rk.a() MathHelper.getRandomUUID: 버전 4 · 변형 2 비트
fn random_uuid() -> u128 {
    use std::hash::{BuildHasher, Hasher};
    let s = std::collections::hash_map::RandomState::new();
    let mut a = s.build_hasher();
    a.write_u64(0x5DEE_CE66);
    let mut b = s.build_hasher();
    b.write_u64(0xB);
    let hi = (a.finish() & !0xF000) | 0x4000;
    let lo = (b.finish() & 0x3FFF_FFFF_FFFF_FFFF) | 0x8000_0000_0000_0000;
    ((hi as u128) << 64) | lo as u128
}

/// abx 위더의 i_(): 글 = h_() (이름 붙였으면 그 이름, 아니면 서버 번역 "Wither"), 호버 = vg.bv() show_entity, 끼워넣기 = UUID.
/// 호버 dn 키 순서는 HashMap 버킷 (name 8 · id 11 · type 12). json 키 순서는 미확인 (클라가 읽는 값은 같다)
pub fn wither_name(custom: &str, uuid: u128) -> String {
    let name = if custom.is_empty() { "Wither" } else { custom };
    let u = crate::mob::more::uuid_str(uuid);
    let q = |v: &str| format!("\"{}\"", v.replace('\\', "\\\\").replace('"', "\\\""));
    let hover = format!("{{name:{},id:{},type:{}}}", q(name), q(&u), q("minecraft:wither"));
    serde_json::json!({
        "text": name,
        "hoverEvent": { "action": "show_entity", "value": { "text": hover } },
        "insertion": u,
    })
    .to_string()
}

#[derive(Default)]
struct State {
    /// 위더 eid → (차원, om)
    withers: HashMap<i32, (i32, Info)>,
    /// ayr.c · ayr.j (20 틱 세기)
    dragon: Option<(Info, i32)>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

/// 지금 이 서버(모든 차원) 플레이어 eid 로 1.12 패킷을 보낸다 (차원을 옮긴 사람도 찾음)
fn sender(srv: &Server) -> impl FnMut(i32, Out) + '_ {
    move |eid, o| {
        if let Some(p) = crate::dim::all_players(srv).find(|p| p.eid == eid) {
            p.conn.send(super::wire::raw12(o));
        }
    }
}

/// 차원 틱 끝 (dim::tick_here): 이 차원 위더·엔드 드래곤 막대를 맞춘다
pub fn tick(srv: &mut Server) {
    if !super::combat::on(srv) {
        return;
    }
    let dim = srv.world.dim;
    let srv: &Server = srv;
    let mut send = sender(srv);
    STATE.with(|st| {
        let mut st = st.borrow_mut();
        // ── 위더 (abx) ──
        let mut seen = Vec::new();
        for m in srv.mobs.list.iter().filter(|m| m.kind == crate::mob::Kind::Wither && !m.removed) {
            seen.push(m.eid);
            let e = st.withers.entry(m.eid).or_insert_with(|| {
                let mut i = Info::new(wither_name("", m.uuid), PURPLE, PROGRESS);
                i.darken = true;
                (dim, i)
            });
            let info = &mut e.1;
            // c(String) 이름 붙임 → a(i_())
            info.set_name(wither_name(&m.custom_name, m.uuid), &mut send);
            // M(): 살아 있을 때만 (isMovementBlocked 면 AI 작업이 돌지 않음)
            if m.health > 0.0 {
                info.set_pct(m.health / m.max_health(), &mut send);
            }
            let now: Vec<i32> = m.track.watchers.iter().copied().collect();
            info.sync_players(&now, &mut send);
        }
        // 세계에서 빠진 위더: 추적기가 모두 놓는다 → c(oq) 마다 REMOVE
        let gone: Vec<i32> = st.withers.iter().filter(|(eid, (d, _))| *d == dim && !seen.contains(eid)).map(|(e, _)| *e).collect();
        for eid in gone {
            if let Some((_, mut info)) = st.withers.remove(&eid) {
                info.sync_players(&[], &mut send);
            }
        }
        // ── 엔드 드래곤 (ayr) ──
        if dim == 1 {
            let (info, j) = st.dragon.get_or_insert_with(|| {
                let mut i = Info::new(serde_json::json!({ "translate": "entity.EnderDragon.name" }).to_string(), PINK, PROGRESS);
                i.music = true;
                i.fog = true;
                (i, 0)
            });
            match &srv.dims.here.end.dragon {
                // b(abd): 살아 있는 틱·죽는 틱 모두
                Some(d) => info.set_pct(d.health.max(0.0) / DRAGON_MAX, &mut send),
                // a(abd) 죽음 끝: a(0.0F)
                None => info.set_pct(0.0, &mut send),
            }
            // d(!k)
            info.set_visible(srv.dims.here.end.dragon.is_some(), &mut send);
            *j += 1;
            if *j >= 20 {
                // vk.a (aC 살아 있음) · vk.a(0,128,0,192): 거리² ≤ 192²
                let now: Vec<i32> = srv
                    .players
                    .iter()
                    .filter(|p| p.joined && !p.dead && p.health > 0.0)
                    .filter(|p| p.x * p.x + (p.y - 128.0) * (p.y - 128.0) + p.z * p.z <= 192.0 * 192.0)
                    .map(|p| p.eid)
                    .collect();
                info.sync_players(&now, &mut send);
                *j = 0;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(o: &Out) -> (i32, i32) {
        // id varint 0x0C, UUID 16, 동작 varint
        assert_eq!(o.0[0], 0x0C);
        (o.0[0] as i32, o.0[17] as i32)
    }

    #[test]
    fn add_pct_remove_follow_om() {
        let mut got: Vec<(i32, i32)> = Vec::new();
        let mut send = |p: i32, o: Out| got.push((p, decode(&o).1));
        let mut i = Info::new("{\"text\":\"Wither\"}".into(), PURPLE, PROGRESS);
        i.darken = true;
        i.add(7, &mut send);
        i.add(7, &mut send); // 이미 있음 → 안 보냄
        i.set_pct(1.0, &mut send); // 같은 값 → 안 보냄
        i.set_pct(0.5, &mut send);
        i.sync_players(&[8], &mut send); // 7 빼기, 8 넣기
        i.set_visible(false, &mut send);
        i.set_pct(0.25, &mut send); // 안 보임 → 안 보냄
        i.add(9, &mut send); // 안 보임 → 모음에만
        i.set_visible(true, &mut send);
        assert_eq!(got, vec![(7, ADD), (7, PCT), (7, REMOVE), (8, ADD), (8, REMOVE), (8, ADD), (9, ADD)]);
    }

    #[test]
    fn add_packet_layout_and_flags() {
        let mut i = Info::new("{\"translate\":\"entity.EnderDragon.name\"}".into(), PINK, PROGRESS);
        i.music = true;
        i.fog = true;
        // createFog 도 2 → 2|2 = 2
        assert_eq!(i.flags(), 2);
        let o = i.packet(ADD);
        let n = i.name.len();
        // 0x0C · UUID 16 · 동작 0 · 글 (길이 varint 1 + n) · f32 1.0 · 색 0 · 모양 0 · 깃발 2
        assert_eq!(o.0.len(), 1 + 16 + 1 + 1 + n + 4 + 1 + 1 + 1);
        assert_eq!(&o.0[o.0.len() - 7..], &[0x3F, 0x80, 0, 0, 0, 0, 2]);
        let mut w = Info::new("{}".into(), PURPLE, PROGRESS);
        w.darken = true;
        assert_eq!(w.flags(), 1);
        assert_eq!(*w.packet(ADD).0.last().unwrap(), 1);
        assert_eq!(w.packet(ADD).0[w.packet(ADD).0.len() - 3], PURPLE as u8);
        // 버전 4 UUID
        assert_eq!((i.uuid >> 76) & 0xF, 4);
    }

    #[test]
    fn wither_name_custom() {
        let v: serde_json::Value = serde_json::from_str(&wither_name("", 1)).unwrap();
        assert_eq!(v["text"], "Wither");
        assert_eq!(v["insertion"], "00000000-0000-0000-0000-000000000001");
        assert!(v["hoverEvent"]["value"]["text"].as_str().unwrap().starts_with("{name:\"Wither\",id:"));
        let v: serde_json::Value = serde_json::from_str(&wither_name("Bob", 1)).unwrap();
        assert_eq!(v["text"], "Bob");
    }

    // ───── 서버 통째 (test_server) ─────

    /// 받은 1.12 보스 막대 동작들 (RAW12 0xF0 varint 2바이트 · 안 0x0C · UUID · 동작)
    fn actions(rx: &std::sync::mpsc::Receiver<crate::conn::Msg>) -> Vec<i32> {
        let mut v = Vec::new();
        while let Ok(m) = rx.try_recv() {
            if let crate::conn::Msg::Packet(b) = m {
                if b.len() > 19 && b[0] == 0xF0 && b[1] == 0x01 && b[2] == 0x0C {
                    v.push(b[19] as i32);
                }
            }
        }
        v
    }

    fn server(tag: &str, v12: bool) -> (Server, std::sync::mpsc::Receiver<crate::conn::Msg>) {
        let mut srv = crate::server::test_server(tag, 1);
        if v12 {
            srv.props.ver = crate::ver::SrvVer::V1_12_2;
        }
        let (conn, rx) = crate::conn::Conn::test();
        let mut p = crate::player::Player::new(100, "w".into(), 100, conn);
        p.joined = true;
        p.y = 100.0;
        srv.players.push(p);
        STATE.with(|s| *s.borrow_mut() = State::default());
        (srv, rx)
    }

    fn cleanup(tag: &str) {
        STATE.with(|s| *s.borrow_mut() = State::default());
        let _ = std::fs::remove_dir_all(crate::scratch().join(format!("srv-{tag}-{}", std::process::id())));
    }

    #[test]
    fn wither_follows_tracker_and_health() {
        let (mut srv, rx) = server("bb-wither", true);
        let mut m = crate::mob::Mob::new(crate::mob::Kind::Wither, 0.5, 100.0, 0.5, 1);
        m.eid = 7;
        srv.mobs.list.push(m);
        // 아직 추적 안 함 → 아무것도
        tick(&mut srv);
        assert!(actions(&rx).is_empty());
        srv.mobs.list[0].track.watchers.insert(100);
        tick(&mut srv);
        assert_eq!(actions(&rx), vec![ADD]);
        // 위더는 체력 1/3 로 태어난다 (abx 소환 중 체력이 차오름) — 바뀌면 PCT 한 번
        let pct0 = STATE.with(|s| s.borrow().withers[&7].1.pct);
        let h = srv.mobs.list[0].max_health() * 0.5;
        srv.mobs.list[0].health = h;
        tick(&mut srv);
        tick(&mut srv);
        assert_eq!(actions(&rx), if pct0 == 0.5 { vec![] } else { vec![PCT] });
        assert_eq!(STATE.with(|s| s.borrow().withers[&7].1.pct), 0.5);
        // 이름 붙임 → NAME
        srv.mobs.list[0].custom_name = "Bob".into();
        tick(&mut srv);
        assert_eq!(actions(&rx), vec![NAME]);
        // 세계에서 빠짐 → REMOVE
        srv.mobs.list.clear();
        tick(&mut srv);
        assert_eq!(actions(&rx), vec![REMOVE]);
        assert!(STATE.with(|s| s.borrow().withers.is_empty()));
        cleanup("bb-wither");
    }

    #[test]
    fn server_1_8_9_sends_nothing() {
        let (mut srv, rx) = server("bb-189", false);
        let mut m = crate::mob::Mob::new(crate::mob::Kind::Wither, 0.5, 100.0, 0.5, 1);
        m.eid = 7;
        m.track.watchers.insert(100);
        srv.mobs.list.push(m);
        for _ in 0..40 {
            tick(&mut srv);
        }
        assert!(actions(&rx).is_empty());
        assert!(STATE.with(|s| s.borrow().withers.is_empty()));
        cleanup("bb-189");
    }

    #[test]
    fn dragon_joins_every_20_within_192() {
        let (mut srv, rx) = server("bb-dragon", true);
        srv.world.dim = 1;
        srv.dims.here.end.dragon = Some(crate::end::Dragon::new(0.0, 128.0, 0.0, 0.0, 5));
        // 19 틱까지는 넣지 않음, 20 번째 j() 에서 ADD
        for _ in 0..19 {
            tick(&mut srv);
        }
        assert!(actions(&rx).is_empty());
        tick(&mut srv);
        assert_eq!(actions(&rx), vec![ADD]);
        // 193 칸 밖 → 다음 j() 에서 REMOVE
        srv.players[0].x = 193.0;
        srv.players[0].y = 128.0;
        srv.players[0].z = 0.0;
        for _ in 0..20 {
            tick(&mut srv);
        }
        assert_eq!(actions(&rx), vec![REMOVE]);
        // 다시 192 칸 (경계 포함) → ADD, 드래곤 체력 100 → PCT 0.5
        srv.players[0].x = 192.0;
        for _ in 0..20 {
            tick(&mut srv);
        }
        assert_eq!(actions(&rx), vec![ADD]);
        srv.dims.here.end.dragon.as_mut().unwrap().health = 100.0;
        tick(&mut srv);
        assert_eq!(actions(&rx), vec![PCT]);
        // 드래곤 사라짐 → a(0) PCT 뒤 d(false) REMOVE
        srv.dims.here.end.dragon = None;
        tick(&mut srv);
        assert_eq!(actions(&rx), vec![PCT, REMOVE]);
        cleanup("bb-dragon");
    }
}
