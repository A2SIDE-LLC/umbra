//! ---- mods v6 서버 ---- import 모듈 `mc_srv_event` (묶음 `server`) 과 `mc_net` 서버 쪽 (묶음 `server`). docs/lanes/mods-v6-server.md §2·§3.
//!
//! `subscribe`·`unsubscribe` 는 언제든 (`mc_server_init` 포함). `get`·`cancel`·`set_*`·`suggest` 는 `mc_server_event` 안에서만 —
//! 사건은 [`super::event::CUR`] 에 있다.

use super::event::{self, kind, CUR, POST, PRE};
use super::run::{mem_of, slice, SState};
use crate::server::Server;
use wasmtime::{Caller, Linker};

const M: &str = super::MOD_SRV_EVENT;
const N: &str = super::MOD_NET;

/// 모드마다 v6 상태 (SState.v6)
#[derive(Clone, Debug, Default)]
pub struct ModEv {
    /// (종류, 단계 비트, priority)
    pub subs: Vec<(i32, i32, i32)>,
    /// 명령 (이름, op 단계)
    pub cmds: Vec<(String, i32)>,
    /// 모드 마법 부여 (`모드id:이름`, 최대 단계)
    pub enchs: Vec<(String, i32)>,
}

/// 다른 모드가 등록한 마법 부여의 최대 단계 (버스 표 — 틱마다·사건마다 실행기에서 다시 읽는다)
pub fn registered_ench(srv: &Server, name: &str) -> Option<i32> {
    srv.v5.as_ref()?.v6.enchs.iter().find(|(n, _)| n == name).map(|(_, m)| *m)
}

fn server<'a>(c: &mut Caller<'_, SState>) -> Option<&'a mut Server> {
    let p = c.data().srv;
    if p == 0 {
        return None;
    }
    // 안전: srvdata.rs 와 같다
    Some(unsafe { &mut *(p as *mut Server) })
}

/// 지금 사건을 고친다 (없으면 None)
fn with_cur<R>(f: impl FnOnce(&mut event::Event) -> R) -> Option<R> {
    CUR.with(|c| c.borrow_mut().as_mut().map(f))
}

pub fn link(l: &mut Linker<SState>) {
    use crate::v5::hosttrace::HostLink;
    // 구독: 종류 1..=22 와 WORLD_SAVE(29), 단계 비트(1 PRE 2 POST), priority 작을수록 먼저. 다시 부르면 바꿈. phases 0 = 풀기
    l.host(M, "subscribe", |mut c: Caller<'_, SState>, k: i32, phases: i32, prio: i32| -> i32 {
        if !((1..=kind::EXPLOSION).contains(&k) || k == kind::WORLD_SAVE) || phases & !(PRE | POST) != 0 {
            return -1;
        }
        // PRE 가 없는 종류에 PRE 만 달라면 -1
        let phases = if event::has_pre(k) { phases } else { phases & POST };
        let st = c.data_mut();
        st.v6.subs.retain(|(kk, _, _)| *kk != k);
        if phases != 0 {
            st.v6.subs.push((k, phases, prio));
        }
        0
    })
    .unwrap();
    l.host(M, "unsubscribe", |mut c: Caller<'_, SState>, k: i32| -> i32 {
        c.data_mut().v6.subs.retain(|(kk, _, _)| *kk != k);
        0
    })
    .unwrap();
    // 지금 사건 바이트 (event.rs Event::encode) — 전체 길이, 사건 밖이면 -1
    l.host(M, "get", |mut c: Caller<'_, SState>, p: i32, cap: i32| -> i32 {
        let Some(b) = with_cur(|e| e.encode()) else { return -1 };
        let Some((mem, _)) = mem_of(&mut c) else { return -1 };
        let n = b.len().min(cap.max(0) as usize);
        let p = p as u32 as usize;
        let Some(d) = p.checked_add(n).and_then(|e| mem.get_mut(p..e)) else { return -1 };
        d.copy_from_slice(&b[..n]);
        b.len() as i32
    })
    .unwrap();
    // 막기/풀기 (PRE·막을 수 있는 종류만)
    l.host(M, "cancel", |_c: Caller<'_, SState>, on: i32| -> i32 {
        with_cur(|e| {
            if !e.cancellable {
                return -1;
            }
            e.cancelled = on != 0;
            0
        })
        .unwrap_or(-1)
    })
    .unwrap();
    l.host(M, "cancelled", |_c: Caller<'_, SState>| -> i32 { with_cur(|e| e.cancelled as i32).unwrap_or(-1) }).unwrap();
    // 숫자 칸 고치기 (그 종류가 허락한 칸만, 유한한 값)
    l.host(M, "set_num", |_c: Caller<'_, SState>, k: i32, v: f64| -> i32 {
        with_cur(|e| {
            if !(0..32).contains(&k) || e.num_mut & (1 << k) == 0 || !v.is_finite() || k as usize >= e.nums.len() {
                return -1;
            }
            e.nums[k as usize] = v;
            0
        })
        .unwrap_or(-1)
    })
    .unwrap();
    // 바이트 칸 고치기 (채팅 글 — UTF-8, 256 바이트까지)
    l.host(M, "set_data", |mut c: Caller<'_, SState>, p: i32, n: i32| -> i32 {
        let Some((mem, _)) = mem_of(&mut c) else { return -1 };
        let Some(b) = slice(mem, p, n).filter(|b| b.len() <= 256 && std::str::from_utf8(b).is_ok()).map(|b| b.to_vec()) else { return -1 };
        with_cur(|e| {
            if !e.data_mut {
                return -1;
            }
            e.data = b;
            0
        })
        .unwrap_or(-1)
    })
    .unwrap();
    // 칸 목록 고치기 (폭발: 원래 목록의 부분집합만 남는다 — 원래 순서). count 개 (i32 x,y,z)
    l.host(M, "set_list", |mut c: Caller<'_, SState>, p: i32, count: i32| -> i32 {
        if !(0..=65536).contains(&count) {
            return -1;
        }
        let Some((mem, _)) = mem_of(&mut c) else { return -1 };
        let Some(b) = slice(mem, p, count * 12).map(|b| b.to_vec()) else { return -1 };
        let keep: std::collections::HashSet<(i32, i32, i32)> = b.chunks_exact(12).map(|c| (i32::from_le_bytes(c[0..4].try_into().unwrap()), i32::from_le_bytes(c[4..8].try_into().unwrap()), i32::from_le_bytes(c[8..12].try_into().unwrap()))).collect();
        with_cur(|e| {
            if !e.list_mut {
                return -1;
            }
            e.list.retain(|p| keep.contains(p));
            0
        })
        .unwrap_or(-1)
    })
    .unwrap();
    // 탭 완성 답 하나 더하기 (CMD_COMPLETE 안에서만, 64 개·하나 100 바이트까지)
    l.host(M, "suggest", |mut c: Caller<'_, SState>, p: i32, n: i32| -> i32 {
        let Some((mem, _)) = mem_of(&mut c) else { return -1 };
        let Some(s) = slice(mem, p, n).filter(|b| b.len() <= 100).and_then(|b| std::str::from_utf8(b).ok()).map(String::from) else { return -1 };
        with_cur(|e| {
            if e.kind != kind::CMD_COMPLETE || e.suggest.len() >= 64 {
                return -1;
            }
            e.suggest.push(s);
            0
        })
        .unwrap_or(-1)
    })
    .unwrap();

    // ------------------------------------------------------ mc_net (서버 쪽)
    // 같은 모드 클라 쪽으로 바이트 (S3F gesshoku:net). eid -1 = v5 확인을 마친 모든 플레이어 (이 차원). 보낸 통 수, 한도 넘김·없는 대상 -1
    l.host(N, "send_to", |mut c: Caller<'_, SState>, eid: i32, p: i32, n: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let Some((mem, st)) = mem_of(&mut c) else { return -1 };
        let Some(b) = slice(mem, p, n).filter(|b| b.len() <= event::NET_MAX).map(|b| b.to_vec()) else { return -1 };
        let id = st.id.clone();
        send_net(srv, &id, eid, &b)
    })
    .unwrap();
}

/// 모드 id 의 클라 쪽으로 (한도: 플레이어·모드마다 한 틱 [`event::NET_OUT_PER_TICK`] 통·[`event::NET_OUT_BYTES_PER_TICK`] 바이트)
pub fn send_net(srv: &mut Server, id: &str, eid: i32, data: &[u8]) -> i32 {
    let tick = srv.tick;
    let targets: Vec<usize> = (0..srv.players.len()).filter(|&i| srv.players[i].joined && srv.players[i].v5.st == super::srv::St::Ready && (eid == -1 || srv.players[i].eid == eid)).collect();
    if targets.is_empty() {
        return -1;
    }
    let body = event::net_encode(id, data);
    let mut sent = 0;
    for i in targets {
        let pe = srv.players[i].eid;
        let v = srv.v5.as_mut().unwrap();
        if !event::net_count(&mut v.v6.net_out, (pe, id.to_string()), tick, data.len(), event::NET_OUT_PER_TICK, event::NET_OUT_BYTES_PER_TICK) {
            v.v6.net_dropped += 1;
            continue;
        }
        let mut o = crate::proto::Out::id(0x3F);
        o.string(event::CH_NET).bytes(&body);
        srv.players[i].conn.send(o);
        sent += 1;
    }
    if sent == 0 {
        -1
    } else {
        sent
    }
}
