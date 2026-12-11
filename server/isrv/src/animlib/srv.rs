//! ---- animlib ---- 서버 쪽: 서버 모드가 엔티티에 클립을 튼다 — import 모듈 `mc_srv_anim` (그룹 server, 클라는 트랩). docs/lanes/animlib.md §5.
//!
//! - 재생 상태는 이 스레드(서버 스레드)의 표에 있다: (엔티티, 주인 모드, 칸) → 층. 틱마다 [`tick`] 이 시간을 흘리고,
//!   그 엔티티를 보는 月蝕 클라(v5 확인을 마친 플레이어 — 플레이어면 자기 자신 포함) 중 **아직 안 보낸 사람**에게 S3F `gesshoku:anim`
//!   재생 패킷을 지금 재생 시각과 함께 보낸다. 그래서 늦게 들어온 사람·다시 보이게 된 사람도 진행 중 위치부터 본다.
//! - 클립이 서버 모드 자원 묶음에 있으면 서버도 읽어 길이·사건 시각을 안다 → 사건 시각이 지나면 그 모드에 `ANIM_EVENT`(26) 사건 (시각 알림만).
//! - 판정·이동은 바꾸지 않는다. 바닐라 클라는 이 채널을 모르니 아무것도 안 보인다.

use super::{flag, parse, split_name, Clip, LoadOpts, LoopMode, Msg, PlayMsg, CH_ANIM, MAX_LAYERS, MAX_NAME, MAX_SLOT};
use crate::proto::Out;
use crate::server::Server;
use crate::v5::run::{mem_of, slice, SState};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use wasmtime::{Caller, Linker};

pub const MODULE: &str = "mc_srv_anim";
pub const IMPORTS: &[&str] = &["play", "stop", "length", "time", "set_mask"];
/// 서버 사건 종류 (mods-sdk srvevent::kind::ANIM_EVENT 와 같다)
pub const EV_ANIM: i32 = 26;
/// 엔티티 수 상한 (서버 전체 재생 층)
const MAX_TOTAL: usize = 4096;

struct Layer {
    eid: i32,
    msg: PlayMsg,
    clip: Option<Arc<Clip>>,
    /// 받은 플레이어 eid
    sent: HashSet<i32>,
    /// 내려가는 중이면 남은 초
    ending: Option<f32>,
}

#[derive(Default)]
struct State {
    layers: Vec<Layer>,
    /// `모드:이름` → 클립 (없으면 None — 클라만 아는 클립도 틀 수 있다)
    cache: HashMap<String, Option<Arc<Clip>>>,
    /// 모드 id → 묶음을 읽었나
    scanned: HashSet<String>,
}

thread_local! {
    static ST: RefCell<State> = RefCell::new(State::default());
}

fn mode_of(m: &PlayMsg, c: Option<&Clip>) -> LoopMode {
    if m.flags & flag::LOOP != 0 {
        LoopMode::Loop
    } else if m.flags & flag::HOLD != 0 {
        LoopMode::Hold
    } else {
        c.map_or(LoopMode::Hold, |c| c.mode)
    }
}

/// 모드 묶음의 클립 파일을 모두 읽어 둔다 (처음 찾을 때 한 번)
fn scan(srv: &Server, st: &mut State, modid: &str) {
    if st.scanned.contains(modid) {
        return;
    }
    // 모드 호출 중이면 runner 가 빠져 있다 — 표시하지 않고 다음에 다시
    let Some(r) = srv.v5.as_ref().and_then(|v| v.runner.as_ref()) else { return };
    st.scanned.insert(modid.to_string());
    let Some(m) = r.mods.iter().find(|m| m.manifest.id == modid) else { return };
    let Ok(Some(body)) = crate::v5::custom_section(&m.wasm, "mc189-res") else { return };
    for (name, bytes) in super::bundle_entries(body) {
        if !super::is_clip_file(&name) {
            continue;
        }
        match parse(bytes, &LoadOpts::default()) {
            Ok(cs) => {
                for c in cs {
                    st.cache.entry(format!("{modid}:{}", c.name)).or_insert_with(|| Some(Arc::new(c)));
                }
            }
            Err(e) => eprintln!("[animlib] {modid}/{name}: {e}"),
        }
    }
}

/// 틱마다 모드 호출 전에: 아직 안 읽은 모드 묶음 읽기 (읽은 뒤로는 HashSet 찾기만)
pub fn prescan(srv: &Server) {
    let Some(r) = srv.v5.as_ref().and_then(|v| v.runner.as_ref()) else { return };
    let ids: Vec<String> = ST.with(|s| {
        let st = s.borrow();
        r.mods.iter().map(|m| &m.manifest.id).filter(|id| !st.scanned.contains(id.as_str())).cloned().collect()
    });
    if ids.is_empty() {
        return;
    }
    ST.with(|s| {
        let mut st = s.borrow_mut();
        for id in ids {
            scan(srv, &mut st, &id);
        }
    });
}

fn find_clip(srv: &Server, st: &mut State, full: &str) -> Option<Arc<Clip>> {
    let (m, _) = split_name(full, "");
    scan(srv, st, m);
    st.cache.get(full).cloned().flatten()
}

fn entity_exists(srv: &Server, eid: i32) -> bool {
    srv.players.iter().any(|p| p.eid == eid && p.joined) || srv.mobs.list.iter().any(|m| m.eid == eid && !m.removed)
}

/// 이 엔티티를 보는 月蝕 클라 (플레이어면 자기 자신 포함). 엔티티가 없으면 None
fn viewers(srv: &Server, eid: i32) -> Option<Vec<i32>> {
    let w: Vec<i32> = if let Some(p) = srv.players.iter().find(|p| p.eid == eid && p.joined) {
        p.trk.watchers.iter().copied().chain(std::iter::once(eid)).collect()
    } else if let Some(m) = srv.mobs.list.iter().find(|m| m.eid == eid && !m.removed) {
        m.track.watchers.iter().copied().collect()
    } else {
        return None;
    };
    Some(w.into_iter().filter(|e| srv.players.iter().any(|p| p.eid == *e && p.v5.st == crate::v5::srv::St::Ready)).collect())
}

fn packet(m: &Msg) -> Vec<u8> {
    let mut o = Out::id(0x3F);
    o.string(CH_ANIM).bytes(&m.encode());
    o.0
}

fn send_to(srv: &Server, eids: impl IntoIterator<Item = i32>, body: &[u8]) {
    for e in eids {
        if let Some(p) = srv.players.iter().find(|p| p.eid == e) {
            p.conn.send_raw(body.to_vec());
        }
    }
}

/// 재생 시작 (같은 주인·칸이면 바꾼다). 돌려주는 것: 클립 길이 (서버가 모르는 클립이면 0), 틀리면 -1
pub fn play(srv: &mut Server, owner: &str, mut msg: PlayMsg) -> f32 {
    if msg.clip.len() > MAX_NAME || msg.slot > MAX_SLOT || !entity_exists(srv, msg.eid) {
        return -1.0;
    }
    msg.owner = owner.to_string();
    msg.flags &= flag::ALL;
    let (fi, fo, sp, w, t) = (msg.fade_in, msg.fade_out, msg.speed, msg.weight, msg.time);
    if ![fi, fo, sp, w, t].iter().all(|x| x.is_finite()) {
        return -1.0;
    }
    msg.fade_in = fi.clamp(0.0, 10.0);
    msg.fade_out = fo.clamp(0.0, 10.0);
    msg.speed = sp.clamp(-8.0, 8.0);
    msg.weight = w.clamp(0.0, 1.0);
    msg.time = t.max(0.0);
    ST.with(|s| {
        let mut st = s.borrow_mut();
        let clip = find_clip(srv, &mut st, &msg.clip);
        let len = clip.as_ref().map_or(0.0, |c| c.length);
        // 같은 칸: RESTART 없고 같은 클립이면 그대로
        if let Some(i) = st.layers.iter().position(|l| l.eid == msg.eid && l.msg.owner == msg.owner && l.msg.slot == msg.slot && l.ending.is_none()) {
            if st.layers[i].msg.clip == msg.clip && msg.flags & flag::RESTART == 0 {
                return len;
            }
            st.layers.remove(i);
        }
        let per_ent = st.layers.iter().filter(|l| l.eid == msg.eid).count();
        if per_ent >= MAX_LAYERS || st.layers.len() >= MAX_TOTAL {
            return -1.0;
        }
        // 이미 보낸 사람이 없으니 다음 tick 이 보는 사람 모두에게 보낸다 — 같은 틱에 바로 보내려고 여기서도 보낸다
        let mut l = Layer { eid: msg.eid, msg, clip, sent: HashSet::new(), ending: None };
        if let Some(v) = viewers(srv, l.eid) {
            send_to(srv, v.iter().copied(), &packet(&Msg::Play(l.msg.clone())));
            l.sent.extend(v);
        }
        st.layers.push(l);
        len
    })
}

/// 멈춤 (slot 0xFF = 이 모드의 모든 칸). 멈춘 층 수
pub fn stop(srv: &mut Server, owner: &str, eid: i32, slot: u8, fade: f32) -> i32 {
    let fade = if fade.is_finite() { fade.clamp(0.0, 10.0) } else { 0.0 };
    ST.with(|s| {
        let mut st = s.borrow_mut();
        let mut n = 0;
        let mut who = HashSet::new();
        for l in st.layers.iter_mut().filter(|l| l.eid == eid && l.msg.owner == owner && (slot == 0xFF || l.msg.slot == slot) && l.ending.is_none()) {
            l.ending = Some(fade);
            who.extend(l.sent.iter().copied());
            n += 1;
        }
        if n > 0 {
            send_to(srv, who, &packet(&Msg::Stop { eid, owner: owner.to_string(), slot, fade }));
        }
        n
    })
}

/// 지금 재생 시간 (초). 없으면 -1
pub fn time(owner: &str, eid: i32, slot: u8) -> f32 {
    ST.with(|s| s.borrow().layers.iter().find(|l| l.eid == eid && l.msg.owner == owner && l.msg.slot == slot && l.ending.is_none()).map_or(-1.0, |l| l.msg.time))
}

/// 가림 바꾸기 (다시 보낸다)
pub fn set_mask(srv: &mut Server, owner: &str, eid: i32, slot: u8, mask: Vec<(String, f32)>) -> bool {
    ST.with(|s| {
        let mut st = s.borrow_mut();
        let Some(l) = st.layers.iter_mut().find(|l| l.eid == eid && l.msg.owner == owner && l.msg.slot == slot && l.ending.is_none()) else { return false };
        l.msg.mask = mask;
        l.msg.flags &= !flag::RESTART;
        send_to(srv, l.sent.iter().copied(), &packet(&Msg::Play(l.msg.clone())));
        true
    })
}

/// 클립 길이 (서버 묶음에서). 모르면 -1
pub fn length(srv: &Server, full: &str) -> f32 {
    ST.with(|s| find_clip(srv, &mut s.borrow_mut(), full).map_or(-1.0, |c| c.length))
}

/// 틱마다 (몹 틱 뒤): 시간 흘리기 · 새로 보게 된 사람에게 보내기 · 사건 시각 알림 · 끝난 층 지우기
pub fn tick(srv: &mut Server) {
    let empty = ST.with(|s| s.borrow().layers.is_empty());
    if empty {
        return;
    }
    let dt = 0.05f32;
    let mut events: Vec<(String, i32, u8, f32, u8, String)> = Vec::new();
    ST.with(|s| {
        let mut st = s.borrow_mut();
        let mut keep = Vec::with_capacity(st.layers.len());
        for mut l in std::mem::take(&mut st.layers) {
            let Some(v) = viewers(srv, l.eid) else { continue };
            if let Some(f) = l.ending.as_mut() {
                *f -= dt;
                if *f <= 0.0 {
                    continue;
                }
            }
            if l.clip.is_none() {
                l.clip = find_clip(srv, &mut st, &l.msg.clip);
            }
            let t0 = l.msg.time;
            l.msg.time += dt * l.msg.speed;
            if let Some(c) = &l.clip {
                let mode = mode_of(&l.msg, Some(c));
                if l.ending.is_none() {
                    c.events_between(t0, l.msg.time, mode, |e, et| events.push((l.msg.owner.clone(), l.eid, l.msg.slot, et, e.kind as u8, e.name.clone())));
                }
                if mode == LoopMode::Once && l.msg.time >= c.length + l.msg.fade_out {
                    continue;
                }
            }
            // 새로 보게 된 사람에게 지금 시각부터 (내려가는 중인 층은 안 보낸다)
            l.sent.retain(|e| v.contains(e));
            if l.ending.is_none() {
                let new: Vec<i32> = v.iter().copied().filter(|e| !l.sent.contains(e)).collect();
                if !new.is_empty() {
                    let mut m = l.msg.clone();
                    m.flags &= !flag::RESTART;
                    send_to(srv, new.iter().copied(), &packet(&Msg::Play(m)));
                    l.sent.extend(new);
                }
            }
            keep.push(l);
        }
        st.layers = keep;
    });
    for (owner, eid, slot, t, kind, name) in events {
        let Some(mi) = srv.v5.as_ref().and_then(|v| v.runner.as_ref()).and_then(|r| r.mods.iter().position(|m| m.manifest.id == owner && m.alive())) else { continue };
        let mut ev = crate::v5::event::Event::new(EV_ANIM, crate::v5::event::POST, vec![eid as f64, slot as f64, t as f64, kind as f64]).with_data(name.into_bytes());
        ev.target = Some(mi);
        crate::v5::event::fire(srv, ev);
    }
}

/// 서버를 닫을 때·시험 사이
pub fn reset() {
    ST.with(|s| *s.borrow_mut() = State::default());
}

/// 시험용: 지금 층 (eid, 주인, 칸, 시간, 받은 사람 수)
pub fn layers_for_test() -> Vec<(i32, String, u8, f32, usize)> {
    ST.with(|s| s.borrow().layers.iter().map(|l| (l.eid, l.msg.owner.clone(), l.msg.slot, l.msg.time, l.sent.len())).collect())
}

fn server<'a>(c: &mut Caller<'_, SState>) -> Option<&'a mut Server> {
    let p = c.data().srv;
    if p == 0 {
        return None;
    }
    // 안전: v5 실행기가 &mut Server 에서 얻은 주소를 훅 호출 동안만 두고, 그동안 바깥은 서버를 만지지 않는다 (v7/body.rs 와 같다)
    Some(unsafe { &mut *(p as *mut Server) })
}

pub fn link(l: &mut Linker<SState>) {
    use crate::v5::hosttrace::HostLink;
    // play(eid, 이름 ptr, len, slot, prio, flags, fade_in, fade_out, speed, weight, start) -> 길이(초) · 서버가 모르는 클립 0 · 틀림 -1
    l.host(MODULE, "play", |mut c: Caller<'_, SState>, eid: i32, np: i32, nl: i32, slot: i32, prio: i32, flags: i32, fi: f32, fo: f32, sp: f32, w: f32, start: f32| -> f32 {
        let Some(srv) = server(&mut c) else { return -1.0 };
        let Some((mem, st)) = mem_of(&mut c) else { return -1.0 };
        let Some(name) = slice(mem, np, nl).and_then(|b| std::str::from_utf8(b).ok()) else { return -1.0 };
        if !(0..=MAX_SLOT as i32).contains(&slot) || !(-128..=127).contains(&prio) || flags as u32 & !flag::ALL != 0 {
            return -1.0;
        }
        let id = st.id.clone();
        let (m, n) = split_name(name, &id);
        let full = format!("{m}:{n}");
        play(srv, &id, PlayMsg { eid, slot: slot as u8, prio: prio as i8, flags: flags as u32, fade_in: fi, fade_out: fo, speed: sp, weight: w, time: start, owner: id.clone(), clip: full, mask: Vec::new() })
    })
    .unwrap();
    l.host(MODULE, "stop", |mut c: Caller<'_, SState>, eid: i32, slot: i32, fade: f32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        if !(0..=MAX_SLOT as i32).contains(&slot) && slot != 255 && slot != -1 {
            return -1;
        }
        let id = c.data().id.clone();
        stop(srv, &id, eid, if slot < 0 { 255 } else { slot as u8 }, fade)
    })
    .unwrap();
    l.host(MODULE, "length", |mut c: Caller<'_, SState>, np: i32, nl: i32| -> f32 {
        let Some(srv) = server(&mut c) else { return -1.0 };
        let Some((mem, st)) = mem_of(&mut c) else { return -1.0 };
        let Some(name) = slice(mem, np, nl).and_then(|b| std::str::from_utf8(b).ok()) else { return -1.0 };
        let (m, n) = split_name(name, &st.id);
        length(srv, &format!("{m}:{n}"))
    })
    .unwrap();
    l.host(MODULE, "time", |c: Caller<'_, SState>, eid: i32, slot: i32| -> f32 {
        if !(0..=MAX_SLOT as i32).contains(&slot) {
            return -1.0;
        }
        time(&c.data().id, eid, slot as u8)
    })
    .unwrap();
    l.host(MODULE, "set_mask", |mut c: Caller<'_, SState>, eid: i32, slot: i32, p: i32, n: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let Some((mem, st)) = mem_of(&mut c) else { return -1 };
        let Some(s) = slice(mem, p, n).and_then(|b| std::str::from_utf8(b).ok()) else { return -1 };
        let Ok(mask) = super::parse_mask(s) else { return -1 };
        if !(0..=MAX_SLOT as i32).contains(&slot) {
            return -1;
        }
        let id = st.id.clone();
        if set_mask(srv, &id, eid, slot as u8, mask) { 0 } else { -1 }
    })
    .unwrap();
}
