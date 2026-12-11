//! [예제 · 판 5 · 보통] 서버 자료·사건·모드 패킷 한 바퀴 (/home). 전체 표: mods-examples/README.md
//!
//! v6 서버 예제 — 자료(`mc_srv_data`)·사건(`mc_srv_event`)·모드 패킷(`mc_net`) 한 바퀴 (docs/lanes/mods-v6-server.md).
//!
//! - `/home` · `/home set` — 모드 명령 등록·탭 완성·플레이어 저장 바이트(`player_data`)·`/tp` 길.
//! - 지역 TNT — 월드 스폰 ±24 칸 안에서는 `PrimedTnt` 폭발의 부술 칸 목록을 비운다 (폭발 자체·엔티티 피해는 정품대로).
//! - 흡혈 검 `srv_showcase:leech_blade` — v5 아이템 + 모드 마법 부여 `srv_showcase:lifesteal` (최대 3).
//!   ENTITY_DAMAGE POST 에서 때린 쪽이 든 검의 단계만큼 때린 피해의 25%를 돌려받는다 (때린 쪽이 든 검이면 2단계로 붙여 준다).
//! - `/ping` — 서버가 `mc_net.send_to` 로 "ping:N", 클라 쪽(`net_recv`)이 "pong:N" 을 되돌려 서버 NET_RECV 가 채팅으로 왕복을 알린다.
//!
//! 같은 wasm 이 클라·isrv 양쪽에서 돈다. `mc_server_init` 은 isrv 만 부른다.
#![no_std]

extern crate alloc;

use alloc::format;
use core::sync::atomic::{AtomicU32, Ordering};
use mc189_mod_sdk::srvevent::{self as se, kind, Event};
use mc189_mod_sdk::{item, mc189_mod_v5, mc189_res, net, reg, srvdata as sd};

mc189_res!("leech_blade.png" => include_bytes!("leech_blade.png"));

const BLADE: &str = r#"{"name":"leech_blade","display":"흡혈 검","tool":{"kind":"sword","level":2,"damage":1.0},"durability":250,"hooks":["hit_entity"],"lore":["맞히면 체력의 일부를 돌려받는다"]}"#;
const ENCH: &str = "srv_showcase:lifesteal";
/// 월드 스폰에서 이만큼(칸) 안이면 TNT 가 블록을 못 부순다
const SAFE: i32 = 24;
/// `/home` 저장 모양: f64 x·y·z (24 바이트)
const HOME_LEN: usize = 24;
/// 명령 번호 (등록 순서)
const CMD_HOME: i32 = 0;
const CMD_PING: i32 = 1;

static PING: AtomicU32 = AtomicU32::new(0);

fn common() {
    reg::item_def(BLADE);
}

fn client() {
    item::model("leech_blade", "leech_blade.png");
}

fn server_init() {
    // 이름은 [a-z0-9_]{1,32}, 정품 명령 이름은 못 가린다. perm 0 = 누구나
    let _ = sd::register_command("home", 0);
    let _ = sd::register_command("ping", 0);
    // 서버는 모드 id 를 앞에 붙인다 — 넘기는 것은 `lifesteal`, 사건·아이템에서 쓰는 이름은 ENCH
    let _ = sd::register_enchant("lifesteal", 3);
    se::subscribe(kind::EXPLOSION, se::PRE, 0);
    se::subscribe(kind::ENTITY_DAMAGE, se::POST, 0);
    se::subscribe(kind::JOIN, se::POST, 0);
    se::subscribe(kind::NET_RECV, se::POST, 0);
}

fn event(e: &Event) -> bool {
    match e.kind {
        kind::CMD_RUN => command(e),
        kind::CMD_COMPLETE => {
            // `/home s` → set
            let t = e.text();
            if (t.starts_with("home ") || t == "home") && "home set".starts_with(t) {
                se::suggest("set");
            }
        }
        kind::EXPLOSION if e.is_pre() => tnt_region(e),
        kind::ENTITY_DAMAGE => lifesteal(e),
        kind::JOIN => grant(e),
        kind::NET_RECV => pong(e),
        _ => {}
    }
    false
}

fn command(e: &Event) {
    let eid = e.int(0);
    match e.int(1) as i32 {
        CMD_HOME => home(eid, e.text()),
        CMD_PING => {
            let n = PING.fetch_add(1, Ordering::Relaxed) + 1;
            let msg = format!("ping:{n}");
            let _ = net::send_to(eid, msg.as_bytes());
        }
        _ => {}
    }
}

/// `/home set` = 지금 자리 저장, `/home` = 저장한 자리로 (정품 /tp)
fn home(eid: i32, args: &str) {
    if args.trim() == "set" {
        let Some(me) = sd::entity(eid) else { return };
        let mut b = [0u8; HOME_LEN];
        b[0..8].copy_from_slice(&me.x.to_le_bytes());
        b[8..16].copy_from_slice(&me.y.to_le_bytes());
        b[16..24].copy_from_slice(&me.z.to_le_bytes());
        if sd::set_player_data(eid, &b) {
            let _ = sd::tell(eid, &format!("집 저장: {:.1} {:.1} {:.1}", me.x, me.y, me.z));
        }
        return;
    }
    let Some(b) = sd::player_data(eid).filter(|b| b.len() >= HOME_LEN) else {
        let _ = sd::tell(eid, "집이 없다 — /home set 먼저");
        return;
    };
    let f = |o: usize| f64::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3], b[o + 4], b[o + 5], b[o + 6], b[o + 7]]);
    let (x, y, z) = (f(0), f(8), f(16));
    if !(x.is_finite() && y.is_finite() && z.is_finite()) {
        return;
    }
    let (yaw, pitch) = sd::entity(eid).map(|i| (i.yaw, i.pitch)).unwrap_or((0.0, 0.0));
    if sd::teleport_to(eid, x, y, z, yaw, pitch) {
        let _ = sd::tell(eid, "집으로");
    }
}

/// 지역(월드 스폰 ±SAFE) 안의 TNT 는 블록을 안 부순다 — 칸 목록에서 빼기만 (폭발·피해·소리는 정품)
fn tnt_region(e: &Event) {
    if e.text() != "PrimedTnt" || e.list.is_empty() {
        return;
    }
    let Some((sx, _, sz)) = sd::world_spawn() else { return };
    let keep: alloc::vec::Vec<(i32, i32, i32)> = e.list.iter().copied().filter(|&(x, _, z)| (x - sx).abs() > SAFE || (z - sz).abs() > SAFE).collect();
    if keep.len() != e.list.len() {
        se::set_list(&keep);
    }
}

/// 든 검이 흡혈 검이면 단계를 붙인다 (다른 길로 얻어도 /join 때처럼)
fn ensure_enchant(eid: i32) -> i32 {
    let mut lvl = sd::enchant_level(eid, -1, ENCH);
    if lvl == 0 {
        if let Some(it) = sd::slot(eid, -1) {
            if it.windows(12).any(|w| w == b"srv_showcase") && sd::enchant(eid, -1, ENCH, 2) {
                lvl = 2;
            }
        }
    }
    lvl.max(0)
}

/// JOIN POST: 흡혈 검을 들고 있으면 모드 마법 부여를 붙여 둔다
fn grant(e: &Event) {
    let eid = e.int(0);
    let _ = ensure_enchant(eid);
}

/// ENTITY_DAMAGE POST: [맞은 eid, 1/2, 원인, 때린 eid, 피해, 맞은 뒤 체력]
fn lifesteal(e: &Event) {
    let amount = e.num(4) as f32;
    let by = e.int(3);
    if by < 0 || amount <= 0.0 {
        return;
    }
    let lvl = ensure_enchant(by);
    if lvl > 0 {
        let _ = sd::heal_entity(by, amount * 0.25 * lvl as f32);
    }
}

/// NET_RECV: 클라가 되돌린 "pong:N"
fn pong(e: &Event) {
    let t = e.text();
    if let Some(n) = t.strip_prefix("pong:") {
        let _ = sd::tell(e.int(0), &format!("모드 패킷 왕복 {n}"));
    }
}

/// 클라 쪽: 서버 "ping:N" → "pong:N"
fn net_recv(d: &[u8]) {
    if let Ok(t) = core::str::from_utf8(d) {
        if t.starts_with("ping:") {
            let msg = format!("pong:{}", &t[5..]);
            let _ = net::send(msg.as_bytes());
        }
    }
}

mc189_mod_v5!(
    id = "srv_showcase",
    name = "서버 예제",
    version = "1.0.0",
    description = "v6 서버 자료·사건·모드 패킷 예제 (/home·지역 TNT·흡혈 검·ping)",
    authors = ["shino"],
    common = common,
    client = client,
    server_init = server_init,
    event = event,
    net_recv = net_recv,
);
