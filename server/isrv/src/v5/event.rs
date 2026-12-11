//! ---- mods v6 서버 ---- 이벤트 버스 (docs/lanes/mods-v6-server.md §2).
//!
//! 모드는 `mc_srv_event.subscribe(kind, phases, priority)` 로 사건 종류를 구독하고, isrv 가 정품 코드 자리마다 [`fire`] 로
//! export `mc_server_event(kind, phase) -> i32` 를 부른다. 사건 내용은 그 호출 동안만 `mc_srv_event.get` 으로 읽고,
//! 앞(PRE) 단계에서는 `cancel`·`set_num`·`set_data`·`set_list` 로 막거나 고칠 수 있다. 돌려준 값 1 = 막기(줄임말).
//!
//! - **순서**: (priority 오름차순, 모드 id 사전순). 막힌 사건도 뒤 구독자에게 계속 간다(`cancelled` 깃발이 보임, 다시 풀 수 있음) —
//!   마지막 상태가 정한다 (Bukkit 과 같은 규칙). 뒤(POST) 단계는 정품 처리가 끝난 뒤의 알림이고 막을 수 없다.
//! - **겹침**: 모드 호출(훅·틱·이벤트) 안에서 생긴 사건은 그 자리에서 부르지 않는다 — 같은 wasm 을 다시 들어갈 수 없다.
//!   PRE 는 **건너뛰고**(막히지 않은 것으로) POST 만 줄에 세웠다가 바깥 호출이 끝난 뒤 순서대로 준다 ([`PENDING_MAX`] 까지).
//! - **예산**: v5 규칙(모드당 틱 창 2 ms, 트랩·epoch 넘김은 그 모드만 내림) + 사건 종류마다 모드당 틱 상한([`kind_cap`]).
//!   상한을 넘긴 종류는 그 틱 남은 동안 그 모드에 안 간다 — 이동(MOVE) 같은 잦은 사건이 틱을 굶기지 못한다.

use crate::server::Server;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};

/// 사건 종류 (번호는 ABI — 바꾸지 않는다)
pub mod kind {
    pub const JOIN: i32 = 1;
    pub const QUIT: i32 = 2;
    pub const CHAT: i32 = 3;
    pub const COMMAND: i32 = 4;
    pub const MOVE: i32 = 5;
    pub const INTERACT_BLOCK: i32 = 6;
    pub const INTERACT_ENTITY: i32 = 7;
    pub const BLOCK_BREAK: i32 = 8;
    pub const BLOCK_PLACE: i32 = 9;
    pub const ENTITY_DAMAGE: i32 = 10;
    pub const ENTITY_DEATH: i32 = 11;
    pub const ENTITY_SPAWN: i32 = 12;
    pub const ITEM_USE: i32 = 13;
    pub const ITEM_DROP: i32 = 14;
    pub const ITEM_PICKUP: i32 = 15;
    pub const INV_CLICK: i32 = 16;
    pub const CHUNK_LOAD: i32 = 17;
    pub const CHUNK_POPULATE: i32 = 18;
    pub const TICK_START: i32 = 19;
    pub const TICK_END: i32 = 20;
    pub const PROJECTILE_HIT: i32 = 21;
    pub const EXPLOSION: i32 = 22;
    /// 대상 하나에게만 (구독 없음): 내 명령 실행 · 탭 완성 · `mc_net` 받기
    pub const CMD_RUN: i32 = 23;
    pub const CMD_COMPLETE: i32 = 24;
    pub const NET_RECV: i32 = 25;
    /// ---- animlib ---- 대상 하나에게만: 내가 튼 클립의 키프레임 사건 시각이 지남 [eid, 칸, 재생 시각, 종류(0 timeline·1 sound·2 particle)] data=사건 이름
    pub const ANIM_EVENT: i32 = 26;
    /// ---- isplug ---- 대상 하나에게만 (서버 플러그인): 스케줄러 작업 때가 됨 [작업 번호, 꼬리표] (src/plugin)
    pub const TASK: i32 = 27;
    /// ---- isplug2 ---- 대상 하나에게만 (서버 플러그인): 쓰는 서비스가 생김·사라짐·바뀜 [상태 1·0·2] data=서비스 이름 (src/plugin/svc.rs)
    pub const SERVICE: i32 = 28;
    /// ---- EK-08 ---- 세계 저장 직전 [flush 0·1] (POST 만, 구독). 여기서 `mc_store` 에 쓴 값은 이 저장에 같이 들어간다
    pub const WORLD_SAVE: i32 = 29;
    /// 구독 마스크가 보는 가장 큰 번호 (23..=28 은 대상 하나에게만 가는 종류라 구독되지 않는다)
    pub const MAX: i32 = 29;
}

/// 단계 (subscribe 의 phases 는 비트 합)
pub const PRE: i32 = 1;
pub const POST: i32 = 2;

/// 줄에 세울 수 있는 POST 사건 수 (넘치면 버리고 로그)
pub const PENDING_MAX: usize = 1024;
/// 모드 하나가 등록할 수 있는 명령 수
pub const CMDS_MAX: usize = 64;

/// 사건 종류마다 모드당 한 틱 상한 (µs). 0 = 따로 없음(틱 창 예산만)
pub fn kind_cap_us(k: i32) -> u64 {
    match k {
        kind::MOVE => 500,
        kind::CHUNK_LOAD | kind::CHUNK_POPULATE => 1000,
        kind::INV_CLICK | kind::ITEM_PICKUP | kind::PROJECTILE_HIT => 1000,
        _ => 0,
    }
}

/// 이 종류에 PRE 단계가 있나 (막을 수 있나)
pub fn has_pre(k: i32) -> bool {
    !matches!(k, kind::JOIN | kind::QUIT | kind::ENTITY_DEATH | kind::CHUNK_LOAD | kind::CHUNK_POPULATE | kind::TICK_START | kind::TICK_END | kind::NET_RECV | kind::ANIM_EVENT | kind::WORLD_SAVE)
}

/// 사건 하나
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Event {
    pub kind: i32,
    pub phase: i32,
    pub cancellable: bool,
    pub cancelled: bool,
    /// 숫자 칸 (종류마다 뜻이 정해져 있다 — 문서 §2 표). eid·좌표·양 모두 f64
    pub nums: Vec<f64>,
    /// 바이트 칸 (채팅 글·명령 줄·이름·`mc_net` 바이트)
    pub data: Vec<u8>,
    /// 칸 목록 (폭발이 부술 블록)
    pub list: Vec<(i32, i32, i32)>,
    /// PRE 에서 모드가 고칠 수 있는 숫자 칸 (비트 k = nums[k])
    pub num_mut: u32,
    pub data_mut: bool,
    pub list_mut: bool,
    /// 탭 완성 답
    pub suggest: Vec<String>,
    /// 대상 하나 (실행기 모드 순번) — CMD_RUN 등
    pub target: Option<usize>,
    /// ---- isplug2 ---- 서버 플러그인 구독자에게만 (콘솔 COMMAND — 모드는 eid 를 플레이어로 믿는다)
    pub plugins_only: bool,
}

impl Event {
    pub fn new(kind: i32, phase: i32, nums: Vec<f64>) -> Event {
        Event { kind, phase, cancellable: phase == PRE && has_pre(kind), nums, ..Default::default() }
    }
    pub fn pre(kind: i32, nums: Vec<f64>) -> Event {
        Event::new(kind, PRE, nums)
    }
    pub fn post(kind: i32, nums: Vec<f64>) -> Event {
        Event::new(kind, POST, nums)
    }
    pub fn with_data(mut self, d: impl Into<Vec<u8>>) -> Event {
        self.data = d.into();
        self
    }
    pub fn muts(mut self, num_mut: u32, data_mut: bool, list_mut: bool) -> Event {
        if self.phase == PRE {
            self.num_mut = num_mut;
            self.data_mut = data_mut;
            self.list_mut = list_mut;
        }
        self
    }
    /// 같은 사건의 POST 사본 (PRE 를 고친 결과를 그대로)
    pub fn to_post(&self) -> Event {
        let mut e = self.clone();
        e.phase = POST;
        e.cancellable = false;
        e.num_mut = 0;
        e.data_mut = false;
        e.list_mut = false;
        e.suggest.clear();
        e
    }
    pub fn num(&self, k: usize) -> f64 {
        self.nums.get(k).copied().unwrap_or(0.0)
    }
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.data).into_owned()
    }

    /// 모드에 주는 바이트 (LE): 0 u16 종류 · 2 u8 단계 · 3 u8 깃발(1 막을 수 있음 2 막힘) · 4 u16 숫자 개수 n · 6 u16 0 ·
    /// 8 f64×n · u32 바이트 길이 + 바이트 · u32 칸 개수 + (i32 x,y,z)×개수
    pub fn encode(&self) -> Vec<u8> {
        let mut o = Vec::with_capacity(16 + self.nums.len() * 8 + self.data.len() + self.list.len() * 12);
        o.extend_from_slice(&(self.kind as u16).to_le_bytes());
        o.push(self.phase as u8);
        o.push(self.cancellable as u8 | (self.cancelled as u8) << 1);
        o.extend_from_slice(&(self.nums.len() as u16).to_le_bytes());
        o.extend_from_slice(&0u16.to_le_bytes());
        for v in &self.nums {
            o.extend_from_slice(&v.to_le_bytes());
        }
        o.extend_from_slice(&(self.data.len() as u32).to_le_bytes());
        o.extend_from_slice(&self.data);
        o.extend_from_slice(&(self.list.len() as u32).to_le_bytes());
        for &(x, y, z) in &self.list {
            o.extend_from_slice(&x.to_le_bytes());
            o.extend_from_slice(&y.to_le_bytes());
            o.extend_from_slice(&z.to_le_bytes());
        }
        o
    }
}

thread_local! {
    /// 지금 모드에 주고 있는 사건 (mc_srv_event import 가 읽고 고친다)
    pub(crate) static CUR: RefCell<Option<Event>> = const { RefCell::new(None) };
    /// ---- 플레이어 피해의 때린 쪽 (tick::hurt_ex 앞에서 부르는 쪽이 세운다 — 죽음 JSON 에는 eid 가 없다)
    static ATTACKER: std::cell::Cell<i32> = const { std::cell::Cell::new(-1) };
    /// ---- 다음 폭발(mob::explode)의 원인 엔티티 종류 이름 (주인이 목록 밖에 있는 TNT·수레·불덩이·침대·수정)
    static BOOM: std::cell::Cell<&'static str> = const { std::cell::Cell::new("") };
}

/// 다음 폭발의 원인 종류 (정품 EntityList 이름: PrimedTnt·MinecartTNT·Fireball·WitherSkull·EnderCrystal, 침대 = "Bed")
pub fn set_boom(kind: &'static str) {
    BOOM.with(|b| b.set(kind));
}
/// 폭발 원인 종류 (세운 것, 없으면 by 의 몹·플레이어 종류, 그것도 없으면 "")
pub fn take_boom(srv: &Server, by: Option<i32>) -> String {
    let k = BOOM.with(|b| b.replace(""));
    if !k.is_empty() {
        return k.into();
    }
    let Some(e) = by else { return String::new() };
    if let Some(m) = srv.mobs.list.iter().find(|m| m.eid == e) {
        return mob_type(m);
    }
    if srv.players.iter().any(|p| p.eid == e) {
        return "Player".into();
    }
    String::new()
}

/// 다음 플레이어 피해(hurt_ex)의 때린 쪽 eid
pub fn set_attacker(eid: i32) {
    ATTACKER.with(|a| a.set(eid));
}

pub fn take_attacker() -> i32 {
    ATTACKER.with(|a| a.replace(-1))
}

/// 모드 명령 하나
#[derive(Clone, Debug, PartialEq)]
pub struct ModCmd {
    pub name: String,
    /// 실행기 모드 순번
    pub mi: usize,
    /// 그 모드 안 번호 (cmd_register 가 돌려준 값)
    pub local: i32,
    /// 필요한 op 단계 (0 = 누구나)
    pub perm: i32,
    /// ---- isplug ---- 플러그인 명령의 권한 노드 (src/plugin/perms.rs) · 거절 글 · 플러그인 명령인가 (콘솔에서도 부름)
    pub node: Option<String>,
    pub deny: Option<String>,
    pub plugin: bool,
}

/// 서버 쪽 버스 상태 (`V5.v6`)
#[derive(Default)]
pub struct Bus {
    /// 종류마다 구독 단계 비트 합 (빠른 거르기)
    pub mask: [u8; 32],
    pub pending: VecDeque<Event>,
    pub dropped: u64,
    pub cmds: Vec<ModCmd>,
    /// 죽음 알림을 이미 준 몹
    pub dead_seen: HashSet<i32>,
    /// 플레이어마다 마지막으로 MOVE 를 준 자리 (eid → x,y,z,yaw,pitch)
    pub move_last: HashMap<i32, (f64, f64, f64, f32, f32)>,
    /// mc_net 틱 셈 ((eid, 모드 순번) → (틱, 개수, 바이트)) — 들어온 것과 나간 것 따로
    pub net_in: HashMap<(i32, String), (u64, u32, usize)>,
    pub net_out: HashMap<(i32, String), (u64, u32, usize)>,
    /// 모든 모드의 마법 부여 이름 (`모드id:이름`, 최대 단계)
    pub enchs: Vec<(String, i32)>,
    pub net_dropped: u64,
}

impl Bus {
    #[inline]
    pub fn wants(&self, k: i32, phase: i32) -> bool {
        (1..=kind::MAX).contains(&k) && self.mask[k as usize] as i32 & phase != 0
    }
}

/// 이 사건 종류·단계를 누가 구독하나 (정품 자리에서 사건을 만들기 전에 본다 — 아무도 없으면 비용 0)
#[inline]
pub fn wants(srv: &Server, k: i32, phase: i32) -> bool {
    srv.v5.as_ref().is_some_and(|v| v.v6.wants(k, phase))
}

/// 사건을 준다. 돌려받은 사건의 `cancelled`·고친 칸을 부르는 쪽이 정품 거절 길로 반영한다.
/// 아무도 구독하지 않았거나 v5 가 없으면 그대로 돌려준다
pub fn fire(srv: &mut Server, ev: Event) -> Event {
    #[cfg(feature = "mods")]
    {
        let Some(v) = srv.v5.as_mut() else { return ev };
        if ev.target.is_none() && !v.v6.wants(ev.kind, ev.phase) {
            return ev;
        }
        if v.busy {
            // 모드 호출 안에서 생긴 사건: PRE 는 건너뛰고 POST 만 줄에
            if ev.phase == POST {
                if v.v6.pending.len() < PENDING_MAX {
                    v.v6.pending.push_back(ev.clone());
                } else {
                    v.v6.dropped += 1;
                    if v.v6.dropped.is_power_of_two() {
                        eprintln!("[isrv] v6 사건 줄이 넘침 — 버린 POST {} 개", v.v6.dropped);
                    }
                }
            }
            return ev;
        }
        let ev = deliver(srv, ev);
        drain(srv);
        ev
    }
    #[cfg(not(feature = "mods"))]
    {
        let _ = srv;
        ev
    }
}

/// PRE 를 주고, 막히지 않았으면 고친 내용 그대로 POST 를 줄 준비까지 — (막혔나, 고친 사건). POST 는 부르는 쪽이 정품 처리 뒤 [`fire`]
pub fn pre(srv: &mut Server, ev: Event) -> (bool, Event) {
    let ev = fire(srv, ev);
    (ev.cancellable && ev.cancelled, ev)
}

#[cfg(feature = "mods")]
fn deliver(srv: &mut Server, mut ev: Event) -> Event {
    let Some(v) = srv.v5.as_mut() else { return ev };
    let Some(mut runner) = v.runner.take() else { return ev };
    v.busy = true;
    let order: Vec<usize> = match ev.target {
        Some(mi) => vec![mi],
        None => runner.subscribers(ev.kind, ev.phase).into_iter().filter(|&mi| !ev.plugins_only || runner.mods[mi].plugin.is_some()).collect(),
    };
    let ptr = srv as *mut Server as usize;
    for mi in order {
        let k = ev.kind;
        let ph = ev.phase;
        // ---- isplug ---- 플러그인 MONITOR 구독자는 보기만 (막기·고치기 잠금, 끝나면 그대로 돌려놓음)
        let lock = ev.target.is_none() && runner.monitor(mi, k);
        let saved = (ev.cancellable, ev.cancelled, ev.num_mut, ev.data_mut, ev.list_mut);
        if lock {
            ev.cancellable = false;
            ev.num_mut = 0;
            ev.data_mut = false;
            ev.list_mut = false;
        }
        CUR.with(|c| *c.borrow_mut() = Some(std::mem::take(&mut ev)));
        let r = runner.call_event(ptr, mi, k, ph);
        ev = CUR.with(|c| c.borrow_mut().take()).unwrap_or_default();
        if lock {
            (ev.cancellable, ev.cancelled, ev.num_mut, ev.data_mut, ev.list_mut) = saved;
        } else if r == 1 && ev.cancellable {
            ev.cancelled = true;
        }
    }
    if let Some(v) = srv.v5.as_mut() {
        v.v6.mask = runner.sub_mask();
        v.v6.cmds = runner.mod_cmds();
        v.v6.enchs = runner.mod_enchs();
        v.runner = Some(runner);
        v.busy = false;
    }
    // 사건 안에서 모드가 바꾼 세계가 깨운 블록 훅 (v5 3단계 줄)
    super::logic::drain_pending(srv);
    ev
}

/// 줄 선 POST 사건 풀기
#[cfg(feature = "mods")]
pub fn drain(srv: &mut Server) {
    let mut n = 0;
    loop {
        let Some(v) = srv.v5.as_mut() else { return };
        if v.busy {
            return;
        }
        let Some(ev) = v.v6.pending.pop_front() else { return };
        n += 1;
        if n > PENDING_MAX {
            let left = v.v6.pending.len() + 1;
            v.v6.pending.clear();
            eprintln!("[isrv] v6 사건 사슬이 {PENDING_MAX} 개를 넘음 — 남은 {left} 개를 버림");
            return;
        }
        if ev.target.is_some() || v.v6.wants(ev.kind, ev.phase) {
            deliver(srv, ev);
        }
    }
}

#[cfg(not(feature = "mods"))]
pub fn drain(_srv: &mut Server) {}

/// 실행기에서 구독 표·명령 표를 다시 읽는다 (세계를 연 뒤·틱마다)
pub fn refresh(srv: &mut Server) {
    #[cfg(feature = "mods")]
    if let Some(v) = srv.v5.as_mut() {
        if let Some(r) = v.runner.as_ref() {
            v.v6.mask = r.sub_mask();
            v.v6.cmds = r.mod_cmds();
            v.v6.enchs = r.mod_enchs();
        }
        let want_chunks = v.v6.wants(kind::CHUNK_LOAD, POST) || v.v6.wants(kind::CHUNK_POPULATE, POST);
        match (&srv.world.v6_chunks, want_chunks) {
            (None, true) => srv.world.v6_chunks = Some(Vec::new()),
            (Some(_), false) => srv.world.v6_chunks = None,
            _ => {}
        }
    }
    #[cfg(not(feature = "mods"))]
    let _ = srv;
}

// ------------------------------------------------------------------ 정품 자리에서 부르는 도우미

/// 틱 앞 (do_tick, 모드 mc_server_tick 바로 앞)
pub fn tick_start(srv: &mut Server) {
    refresh(srv);
    if wants(srv, kind::TICK_START, POST) {
        let t = srv.tick as f64;
        fire(srv, Event::post(kind::TICK_START, vec![t]));
    }
}

/// 세계 저장 직전 (Server::save_all_inner 맨 앞 — 모드 저장소를 쓰기 전)
pub fn world_save(srv: &mut Server, flush: bool) {
    if wants(srv, kind::WORLD_SAVE, POST) {
        fire(srv, Event::post(kind::WORLD_SAVE, vec![flush as u8 as f64]));
    }
}

/// 틱 끝 (do_tick 끝)
pub fn tick_end(srv: &mut Server) {
    if wants(srv, kind::TICK_END, POST) {
        let t = srv.tick as f64;
        fire(srv, Event::post(kind::TICK_END, vec![t]));
    }
    #[cfg(feature = "mods")]
    drain(srv);
}

/// 세계가 모아 둔 청크 사건 (청크를 읽거나 만들거나 꾸민 뒤) — 차원 틱 안에서 플레이어 청크 보내기 뒤
pub fn chunks(srv: &mut Server) {
    let Some(list) = srv.world.v6_chunks.as_mut().map(std::mem::take) else { return };
    for (k, cx, cz, fresh) in list {
        let kd = if k == 0 { kind::CHUNK_LOAD } else { kind::CHUNK_POPULATE };
        if wants(srv, kd, POST) {
            let mut nums = vec![cx as f64, cz as f64];
            if kd == kind::CHUNK_LOAD {
                nums.push(fresh as i32 as f64);
            }
            fire(srv, Event::post(kd, nums));
        }
    }
}

/// 몹 틱 뒤: 이번에 죽은 몹 (정품 pr.a(ow) onDeath 는 몹 목록 한가운데라 거기서 부르지 않고 몰아서) · 사라진 몹 잊기
pub fn deaths(srv: &mut Server) {
    if !wants(srv, kind::ENTITY_DEATH, POST) {
        if let Some(v) = srv.v5.as_mut() {
            v.v6.dead_seen.clear();
        }
        return;
    }
    let fresh: Vec<(i32, f64, f64, f64, String)> = {
        let seen = &srv.v5.as_ref().unwrap().v6.dead_seen;
        srv.mobs.list.iter().filter(|m| m.health <= 0.0 && !seen.contains(&m.eid)).map(|m| (m.eid, m.b.pos.x, m.b.pos.y, m.b.pos.z, mob_type(m))).collect()
    };
    if let Some(v) = srv.v5.as_mut() {
        let alive: HashSet<i32> = srv.mobs.list.iter().map(|m| m.eid).collect();
        v.v6.dead_seen.retain(|e| alive.contains(e));
        v.v6.dead_seen.extend(fresh.iter().map(|f| f.0));
    }
    for (eid, x, y, z, ty) in fresh {
        fire(srv, Event::post(kind::ENTITY_DEATH, vec![eid as f64, 2.0, x, y, z]).with_data(ty));
    }
}

/// 몹 종류 이름 (정품 EntityList 이름, v5 몹은 `모드id:이름`)
pub fn mob_type(m: &crate::mob::Mob) -> String {
    match &m.x {
        crate::mob::Extra::V5(v) => v.def.name.clone(),
        _ => m.kind.name().to_string(),
    }
}

/// 피해 원인 번호 (v5 mc_ent_hook 과 같은 번호)
pub fn src_code(s: crate::mob::living::Source) -> (i32, i32) {
    use crate::mob::living::Source as S;
    match s {
        S::Player { eid } => (1, eid),
        S::Mob { eid, .. } => (2, eid),
        S::Arrow { shooter, .. } => (3, shooter.unwrap_or(-1)),
        S::Explosion { by } => (4, by.unwrap_or(-1)),
        S::OnFire => (5, -1),
        S::Lava => (6, -1),
        S::Drown => (7, -1),
        S::Fall => (8, -1),
        S::OutOfWorld => (9, -1),
        S::Magic { by } => (10, by),
        S::PotionMagic | S::Wither => (10, -1),
        S::InWall => (11, -1),
        _ => (0, -1),
    }
}

/// 플레이어 죽음 JSON 의 번역 키 → 원인 번호
pub fn src_of_json(j: &str) -> i32 {
    let k = j.split("\"translate\":\"").nth(1).and_then(|r| r.split('"').next()).unwrap_or("");
    match k {
        k if k.starts_with("death.attack.player") => 1,
        k if k.starts_with("death.attack.mob") => 2,
        k if k.starts_with("death.attack.arrow") => 3,
        k if k.starts_with("death.attack.explosion") => 4,
        "death.attack.inFire" | "death.attack.onFire" => 5,
        "death.attack.lava" => 6,
        "death.attack.drown" => 7,
        k if k.starts_with("death.attack.fall") || k.starts_with("death.fell") => 8,
        "death.attack.outOfWorld" => 9,
        k if k.starts_with("death.attack.magic") || k.starts_with("death.attack.indirectMagic") || k.starts_with("death.attack.wither") => 10,
        "death.attack.inWall" => 11,
        _ => 0,
    }
}

/// tick::hurt_ex 맨 앞 — PRE (막으면 None = 정품 attackEntityFrom 이 false). 고친 피해를 돌려준다
pub fn player_damage_pre(srv: &mut Server, i: usize, amount: f32, death_json: &str, attacker: i32) -> Option<f32> {
    if !wants(srv, kind::ENTITY_DAMAGE, PRE) {
        return Some(amount);
    }
    let eid = srv.players[i].eid;
    let ev = Event::pre(kind::ENTITY_DAMAGE, vec![eid as f64, 1.0, src_of_json(death_json) as f64, attacker as f64, amount as f64]).muts(1 << 4, false, false);
    let (stop, ev) = pre(srv, ev);
    if stop {
        return None;
    }
    Some(ev.num(4) as f32).filter(|a| a.is_finite()).or(Some(amount))
}

/// tick::hurt_ex 끝 — 들어간 피해 POST (5 = 맞은 뒤 체력)
pub fn player_damage_post(srv: &mut Server, i: usize, amount: f32, death_json: &str, attacker: i32) {
    if !wants(srv, kind::ENTITY_DAMAGE, POST) || i >= srv.players.len() {
        return;
    }
    let p = &srv.players[i];
    let ev = Event::post(kind::ENTITY_DAMAGE, vec![p.eid as f64, 1.0, src_of_json(death_json) as f64, attacker as f64, amount as f64, p.health as f64]);
    fire(srv, ev);
}

/// C07 status 3/4 (lm.a(ci) DROP_ALL_ITEMS/DROP_ITEM) PRE: [eid, id, count, damage, whole]. 막으면 든 칸 S2F 로 클라를 되돌림 (true = 막힘)
pub fn item_drop_pre(srv: &mut Server, i: usize, whole: bool) -> bool {
    if !wants(srv, kind::ITEM_DROP, PRE) {
        return false;
    }
    let p = &srv.players[i];
    let held = p.inv.held;
    let Some(it) = p.inv.main[held].as_ref() else { return false };
    let ev = Event::pre(kind::ITEM_DROP, vec![p.eid as f64, it.id as f64, it.count as f64, it.damage as f64, whole as i32 as f64]);
    if !pre(srv, ev).0 {
        return false;
    }
    if i < srv.players.len() {
        let held = srv.players[i].inv.held;
        srv.send_slot(i, 36 + held as i16);
    }
    true
}

/// 블록 부수기 PRE (lg.b(cj) tryHarvestBlock 머리 / 크리에이티브 lg.a): [eid, x, y, z, state].
/// 막으면 정품이 거절한 부수기처럼 그 칸 S23 + 타일이 있으면 S35 (true = 막힘)
pub fn block_break_pre(srv: &mut Server, i: usize, x: i32, y: i32, z: i32) -> bool {
    if !wants(srv, kind::BLOCK_BREAK, PRE) {
        return false;
    }
    let state = srv.world.get(x, y, z);
    let ev = Event::pre(kind::BLOCK_BREAK, vec![srv.players[i].eid as f64, x as f64, y as f64, z as f64, state as f64]);
    if !pre(srv, ev).0 {
        return false;
    }
    if i < srv.players.len() {
        srv.send_block(i, x, y, z);
        if let Some(t) = crate::tile::get_nbt(srv, x, y, z) {
            srv.players[i].conn.send(crate::tile::tile_packet(&t));
        }
    }
    true
}

/// 블록 부수기 POST: [eid, x, y, z, 부수기 전 state]
pub fn block_break_post(srv: &mut Server, i: usize, x: i32, y: i32, z: i32, state: u16) {
    if !wants(srv, kind::BLOCK_BREAK, POST) || i >= srv.players.len() {
        return;
    }
    let ev = Event::post(kind::BLOCK_BREAK, vec![srv.players[i].eid as f64, x as f64, y as f64, z as f64, state as f64]);
    fire(srv, ev);
}

/// C08 face 255 (lm.a(iw) 아이템만 쓰기 → lg.a(wn,adm,zx) tryUseItem) PRE: [eid, 든 칸 0..8, id, count, damage].
/// 막으면 든 칸 S2F (true = 막힘)
pub fn item_use_pre(srv: &mut Server, i: usize) -> bool {
    if !wants(srv, kind::ITEM_USE, PRE) {
        return false;
    }
    let p = &srv.players[i];
    let held = p.inv.held;
    let (id, count, damage) = p.inv.main[held].as_ref().map(|it| (it.id as f64, it.count as f64, it.damage as f64)).unwrap_or((0.0, 0.0, 0.0));
    let ev = Event::pre(kind::ITEM_USE, vec![p.eid as f64, held as f64, id, count, damage]);
    if !pre(srv, ev).0 {
        return false;
    }
    if i < srv.players.len() {
        let held = srv.players[i].inv.held;
        srv.send_slot(i, 36 + held as i16);
    }
    true
}

/// 이동 PRE (lm.a(ip) — 자리를 받아들이기 직전). 막으면 정품 「moved too quickly」 처럼 지금 자리로 S08.
/// 거르기: 정품 PlayerMoveEvent 처럼 1/256 칸² 넘게 움직였거나 시선이 10° 넘게 돌았을 때만 (그 밖은 사건 없음)
pub fn on_move(srv: &mut Server, i: usize, to: (f64, f64, f64)) -> bool {
    if !wants(srv, kind::MOVE, PRE | POST) {
        return false;
    }
    let p = &srv.players[i];
    let (eid, yaw, pitch) = (p.eid, p.yaw, p.pitch);
    let last = srv.v5.as_ref().and_then(|v| v.v6.move_last.get(&eid).copied()).unwrap_or((p.x, p.y, p.z, yaw, pitch));
    let d2 = (to.0 - last.0).powi(2) + (to.1 - last.1).powi(2) + (to.2 - last.2).powi(2);
    if d2 <= 1.0 / 256.0 && (yaw - last.3).abs() <= 10.0 && (pitch - last.4).abs() <= 10.0 {
        return false;
    }
    let from = (p.x, p.y, p.z);
    let nums = vec![eid as f64, from.0, from.1, from.2, to.0, to.1, to.2, yaw as f64, pitch as f64];
    if wants(srv, kind::MOVE, PRE) {
        let (stop, _) = pre(srv, Event::pre(kind::MOVE, nums.clone()));
        if stop {
            return true;
        }
    }
    if let Some(v) = srv.v5.as_mut() {
        v.v6.move_last.insert(eid, (to.0, to.1, to.2, yaw, pitch));
    }
    if wants(srv, kind::MOVE, POST) {
        fire(srv, Event::post(kind::MOVE, nums));
    }
    false
}

/// 나간 플레이어의 사건 상태 지우기
pub fn forget_player(srv: &mut Server, eid: i32) {
    if let Some(v) = srv.v5.as_mut() {
        v.v6.move_last.remove(&eid);
        v.v6.net_in.retain(|(e, _), _| *e != eid);
        v.v6.net_out.retain(|(e, _), _| *e != eid);
    }
}

// ------------------------------------------------------------------ 모드 명령

/// 정품 명령·별칭 이름인가 (모드 명령은 정품 이름을 못 가린다)
pub fn vanilla_command(name: &str) -> bool {
    crate::cmd::COMMANDS.iter().any(|(n, _, _)| *n == name) || crate::cmd::ALIASES.iter().any(|(_, a)| *a == name)
}

/// 모드 명령 이름 규칙 `[a-z0-9_]{1,32}`
pub fn cmd_name_ok(n: &str) -> bool {
    (1..=32).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// on_chat 의 `/` 갈래 맨 앞: 모든 명령 COMMAND PRE (막으면 아무것도 안 함) → 모드 명령이면 그 모드에 CMD_RUN.
/// 처리했으면 true (정품 명령으로 안 넘긴다)
pub fn on_command(srv: &mut Server, i: usize, line: &str) -> bool {
    let eid = srv.players[i].eid;
    if wants(srv, kind::COMMAND, PRE) {
        let (stop, _) = pre(srv, Event::pre(kind::COMMAND, vec![eid as f64]).with_data(line));
        if stop {
            return true;
        }
    }
    let name = line.split_whitespace().next().unwrap_or("").to_ascii_lowercase();
    // ---- isplug ---- /plugins · /plugin (플러그인 폴더를 준 서버만, src/plugin)
    #[cfg(feature = "mods")]
    if crate::plugin::builtin(srv, Some(i), line) {
        return true;
    }
    let Some(c) = srv.v5.as_ref().and_then(|v| v.v6.cmds.iter().find(|c| c.name == name).cloned()) else { return false };
    // 정품 j.a: 권한이 모자라면 commands.generic.permission (빨강)
    if c.perm > 0 && crate::cmd_perm::op_level(srv, i) < c.perm {
        crate::cmd::send_json(srv, i, r#"{"translate":"commands.generic.permission","color":"red"}"#);
        return true;
    }
    // ---- isplug ---- 플러그인 명령의 권한 노드
    #[cfg(feature = "mods")]
    if let Some(n) = &c.node {
        if !crate::plugin::has_perm(srv, Some(i), n) {
            match &c.deny {
                Some(d) => crate::cmd::send_json(srv, i, &serde_json::json!({"text": d, "color": "red"}).to_string()),
                None => crate::cmd::send_json(srv, i, r#"{"translate":"commands.generic.permission","color":"red"}"#),
            }
            return true;
        }
    }
    let args = line.split_once(' ').map(|(_, r)| r.trim()).unwrap_or("").to_string();
    let mut ev = Event::new(kind::CMD_RUN, POST, vec![eid as f64, c.local as f64]).with_data(args);
    ev.target = Some(c.mi);
    fire(srv, ev);
    if wants(srv, kind::COMMAND, POST) && i < srv.players.len() {
        fire(srv, Event::post(kind::COMMAND, vec![eid as f64]).with_data(line));
    }
    true
}

/// C14 탭 완성: 첫 낱말이면 모드 명령 이름을 더하고, 모드 명령의 인수면 그 모드의 답으로
pub fn complete(srv: &mut Server, i: usize, text: &str, list: &mut Vec<String>) {
    let Some(rest) = text.strip_prefix('/') else { return };
    // ---- isplug ---- /plugins · /plugin 이름·하위 명령·플러그인 이름
    #[cfg(feature = "mods")]
    if crate::plugin::complete(srv, i, rest, list) {
        return;
    }
    let cmds = match srv.v5.as_ref() {
        Some(v) if !v.v6.cmds.is_empty() => v.v6.cmds.clone(),
        _ => return,
    };
    let lvl = crate::cmd_perm::op_level(srv, i);
    match rest.split_once(' ') {
        None => {
            let low = rest.to_ascii_lowercase();
            for c in cmds.iter().filter(|c| c.name.starts_with(&low) && (c.perm <= 0 || lvl >= c.perm) && node_ok(srv, i, c)) {
                list.push(format!("/{}", c.name));
            }
            list.sort();
        }
        Some((name, _)) => {
            let Some(c) = cmds.iter().find(|c| c.name == name.to_ascii_lowercase()) else { return };
            if (c.perm > 0 && lvl < c.perm) || !node_ok(srv, i, c) {
                return;
            }
            let eid = srv.players[i].eid;
            let mut ev = Event::new(kind::CMD_COMPLETE, POST, vec![eid as f64, c.local as f64]).with_data(rest);
            ev.target = Some(c.mi);
            let ev = fire(srv, ev);
            *list = ev.suggest;
        }
    }
}

/// ---- isplug ---- 탭 완성에서 권한 노드가 모자란 플러그인 명령은 안 보인다
fn node_ok(srv: &Server, i: usize, c: &ModCmd) -> bool {
    #[cfg(feature = "mods")]
    if let Some(n) = &c.node {
        return crate::plugin::has_perm(srv, Some(i), n);
    }
    let _ = (srv, i, c);
    true
}

// ------------------------------------------------------------------ mc_net (gesshoku:net)

/// 모드 패킷 채널. 한 통 = u8 모드 id 길이 ‖ id ‖ 바이트
pub const CH_NET: &str = "gesshoku:net";
/// 한 통 바이트 최대 (클라→서버 C17 은 정품 32767 한도 — 머리 빼고)
pub const NET_MAX: usize = 32000;
/// 플레이어·모드마다 한 틱에 받는 통 수·바이트 (넘치면 버림)
pub const NET_IN_PER_TICK: u32 = 8;
pub const NET_IN_BYTES_PER_TICK: usize = 64 << 10;
/// 플레이어·모드마다 한 틱에 보내는 통 수·바이트
pub const NET_OUT_PER_TICK: u32 = 16;
pub const NET_OUT_BYTES_PER_TICK: usize = 256 << 10;

pub fn net_encode(id: &str, data: &[u8]) -> Vec<u8> {
    let mut o = Vec::with_capacity(1 + id.len() + data.len());
    o.push(id.len() as u8);
    o.extend_from_slice(id.as_bytes());
    o.extend_from_slice(data);
    o
}

pub fn net_decode(d: &[u8]) -> Option<(&str, &[u8])> {
    let n = *d.first()? as usize;
    let id = std::str::from_utf8(d.get(1..1 + n)?).ok()?;
    Some((id, &d[1 + n..]))
}

/// 틱 셈 (같은 틱이면 더하고, 넘으면 false)
pub fn net_count(map: &mut HashMap<(i32, String), (u64, u32, usize)>, key: (i32, String), tick: u64, len: usize, max_n: u32, max_b: usize) -> bool {
    let e = map.entry(key).or_insert((tick, 0, 0));
    if e.0 != tick {
        *e = (tick, 0, 0);
    }
    if e.1 >= max_n || e.2 + len > max_b {
        return false;
    }
    e.1 += 1;
    e.2 += len;
    true
}

/// C17 `gesshoku:net` (v5 확인을 마친 月蝕 클라만). 처리했으면 true
pub fn on_net(srv: &mut Server, i: usize, channel: &str, data: &[u8]) -> bool {
    if channel != CH_NET {
        return false;
    }
    #[cfg(feature = "mods")]
    {
        if srv.players[i].v5.st != super::srv::St::Ready {
            return true;
        }
        let Some((id, body)) = net_decode(data) else { return true };
        if body.len() > NET_MAX {
            return true;
        }
        let eid = srv.players[i].eid;
        let tick = srv.tick;
        let Some(v) = srv.v5.as_mut() else { return true };
        let Some(mi) = v.runner.as_ref().and_then(|r| r.mods.iter().position(|m| m.manifest.id == id && m.alive())) else { return true };
        if !net_count(&mut v.v6.net_in, (eid, id.to_string()), tick, body.len(), NET_IN_PER_TICK, NET_IN_BYTES_PER_TICK) {
            v.v6.net_dropped += 1;
            return true;
        }
        let mut ev = Event::new(kind::NET_RECV, POST, vec![eid as f64]).with_data(body);
        ev.target = Some(mi);
        fire(srv, ev);
    }
    #[cfg(not(feature = "mods"))]
    let _ = (srv, i, data);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 바이트_모양() {
        let mut e = Event::pre(kind::CHAT, vec![7.0, 1.5]).with_data("hi");
        e.list.push((1, -2, 3));
        let b = e.encode();
        assert_eq!(&b[0..2], &3u16.to_le_bytes());
        assert_eq!(b[2], 1);
        assert_eq!(b[3], 1, "막을 수 있음");
        assert_eq!(&b[4..6], &2u16.to_le_bytes());
        assert_eq!(f64::from_le_bytes(b[8..16].try_into().unwrap()), 7.0);
        assert_eq!(&b[24..28], &2u32.to_le_bytes());
        assert_eq!(&b[28..30], b"hi");
        assert_eq!(&b[30..34], &1u32.to_le_bytes());
        assert_eq!(i32::from_le_bytes(b[38..42].try_into().unwrap()), -2);
        assert!(!Event::pre(kind::JOIN, vec![]).cancellable, "JOIN 은 막을 수 없음");
        assert!(!Event::post(kind::CHAT, vec![]).cancellable);
    }

    #[test]
    fn 원인_번호() {
        assert_eq!(src_of_json(r#"{"translate":"death.attack.player","with":["a","b"]}"#), 1);
        assert_eq!(src_of_json(r#"{"translate":"death.attack.fall","with":["a"]}"#), 8);
        assert_eq!(src_of_json(r#"{"translate":"death.fell.accident.generic"}"#), 8);
        assert_eq!(src_of_json(r#"{"translate":"death.attack.lava"}"#), 6);
        assert_eq!(src_of_json("{}"), 0);
    }

    #[test]
    fn 넷_셈() {
        let mut m = HashMap::new();
        for _ in 0..NET_IN_PER_TICK {
            assert!(net_count(&mut m, (1, "a".into()), 5, 10, NET_IN_PER_TICK, NET_IN_BYTES_PER_TICK));
        }
        assert!(!net_count(&mut m, (1, "a".into()), 5, 10, NET_IN_PER_TICK, NET_IN_BYTES_PER_TICK), "한 틱 통 수");
        assert!(net_count(&mut m, (1, "a".into()), 6, 10, NET_IN_PER_TICK, NET_IN_BYTES_PER_TICK), "다음 틱 다시");
        assert!(!net_count(&mut m, (2, "a".into()), 6, NET_IN_BYTES_PER_TICK + 1, NET_IN_PER_TICK, NET_IN_BYTES_PER_TICK), "바이트");
        assert_eq!(net_decode(&net_encode("ab", b"xyz")), Some(("ab", &b"xyz"[..])));
        assert_eq!(net_decode(&[5, b'a']), None);
    }
}
