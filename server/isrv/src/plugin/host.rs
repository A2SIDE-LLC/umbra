//! ---- isplug ---- import 모듈 `mc_plugin` (서버 플러그인만 — 모드가 쓰면 run.rs check_imports 가 거부). docs/lanes/isplug.md §3.
//!
//! | import | 서명 | 뜻 |
//! |---|---|---|
//! | `command` | `(json_ptr, len) -> i32` | 명령 등록 `{"name","description","usage","aliases":[..],"permission":"노드","permission_message"}` → 내 명령 번호 (CMD_RUN nums[1]) |
//! | `has_perm` | `(eid, ptr, len) -> i32` | 1 있음 · 0 없음 · -1 훅 밖/없는 플레이어. eid -1 = 콘솔 (언제나 1) |
//! | `schedule` | `(delay, period, tag) -> i32` | 작업 번호 (delay 틱 뒤, period>0 이면 반복). 때가 되면 사건 TASK [번호, tag] |
//! | `cancel_task` | `(id) -> i32` | 1 지움 · 0 없음 (id -1 = 모두) |
//! | `data_read` | `(path_ptr, len, out_ptr, cap) -> i32` | `plugins/<id>/<path>` 전체 길이 (-1 없음·금지) |
//! | `data_write` | `(path_ptr, len, ptr, len) -> i32` | 0 / -1 (4 MiB 까지, 임시 파일 + 이름 바꾸기) |
//! | `data_list` | `(path_ptr, len, out_ptr, cap) -> i32` | 이름 목록 `\n` 구분 (폴더는 끝에 `/`), 전체 길이. 빈 경로 = 데이터 폴더 |
//! | `data_delete` | `(path_ptr, len) -> i32` | 파일 하나 지우기 0 / -1 |
//! | `kick` | `(eid, ptr, len) -> i32` | 정품 S40 끊기 (평문 까닭) |
//! | `reply` | `(ptr, len) -> i32` | 지금 CMD_RUN 의 보낸이에게 평문 한 줄 (플레이어 = 채팅, 콘솔 = 콘솔 출력) |
//! | `svc_provide` | `(name_ptr, len, priority) -> i32` | ---- isplug2 ---- 서비스 열기 → 서비스 번호 (매니페스트 `provides` 이름만, -1 거부) |
//! | `svc_withdraw` | `(name_ptr, len) -> i32` | 1 닫음 · 0 없음 |
//! | `svc_has` | `(name_ptr, len) -> i32` | 1 부를 수 있는 제공자 있음 · 0 없음 |
//! | `svc_call` | `(name_ptr, len, method_ptr, len, body_ptr, len) -> i32` | 답 길이 (답은 `svc_reply`) · 음수 = svc.rs 오류 (-1 없음 · -2 고리 · -3 실패 · -4 인수 · -5 상한 · -6 거절) |
//! | `svc_reply` | `(out_ptr, cap) -> i32` | 마지막 svc_call 답 전체 길이 (cap 만큼 복사) |
//! | `svc_request` | `(what, out_ptr, cap) -> i32` | 제공자: 지금 요청의 0 메서드 · 1 몸통 · 2 부른 플러그인 id · 3 서비스 이름 (-1 요청 밖) |
//! | `svc_return` | `(ptr, len) -> i32` | 제공자: 답 몸통 (64 KiB, 0 / -1) |
//!
//! 경로 규칙은 `mc_srv.file_*` 와 같은 칸 규칙(`[a-z0-9_.-]{1,64}`, 깊이 4, `.`·`..` 금지)에 더해, 길 위 어느 칸도 심링크면 거부한다.

use super::{perms, CmdMeta, IMPORTS, MODULE};
use crate::server::Server;
use crate::v5::run::{mem_of, safe_rel, slice, SState, FILE_MAX};
use std::path::{Path, PathBuf};
use wasmtime::{Caller, Linker};

const _: () = assert!(IMPORTS.len() == 17);

fn server<'a>(c: &mut Caller<'_, SState>) -> Option<&'a mut Server> {
    let p = c.data().srv;
    if p == 0 {
        return None;
    }
    // 안전: srvdata.rs 와 같다 (모드 호출 동안만 두는 주소)
    Some(unsafe { &mut *(p as *mut Server) })
}

fn read(c: &mut Caller<'_, SState>, p: i32, n: i32, max: usize) -> Option<Vec<u8>> {
    let (mem, _) = mem_of(c)?;
    slice(mem, p, n).filter(|b| b.len() <= max).map(|b| b.to_vec())
}

fn read_str(c: &mut Caller<'_, SState>, p: i32, n: i32, max: usize) -> Option<String> {
    String::from_utf8(read(c, p, n, max)?).ok()
}

fn out(c: &mut Caller<'_, SState>, p: i32, cap: i32, b: &[u8]) -> i32 {
    let Some((mem, _)) = mem_of(c) else { return -1 };
    let n = b.len().min(cap.max(0) as usize);
    let p = p as u32 as usize;
    let Some(d) = p.checked_add(n).and_then(|e| mem.get_mut(p..e)) else { return -1 };
    d.copy_from_slice(&b[..n]);
    b.len() as i32
}

fn is_link(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink())
}

/// 데이터 폴더 안 경로 (길 위에 심링크가 없을 때만). 빈 경로 = 데이터 폴더 자체 (`allow_root`)
pub fn data_path(root: &Path, rel: &str, allow_root: bool) -> Option<PathBuf> {
    if !std::fs::symlink_metadata(root).is_ok_and(|m| m.file_type().is_dir()) {
        return None;
    }
    if rel.is_empty() {
        return allow_root.then(|| root.to_path_buf());
    }
    let r = safe_rel(rel)?;
    let mut cur = root.to_path_buf();
    for comp in r.components() {
        cur.push(comp);
        if is_link(&cur) {
            return None;
        }
    }
    Some(cur)
}

fn open_nofollow(p: &Path) -> std::io::Result<std::fs::File> {
    let mut o = std::fs::OpenOptions::new();
    o.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.custom_flags(libc::O_NOFOLLOW);
    }
    o.open(p)
}

pub fn data_read(root: &Path, rel: &str) -> Option<Vec<u8>> {
    use std::io::Read;
    let p = data_path(root, rel, false)?;
    let f = open_nofollow(&p).ok()?;
    let m = f.metadata().ok()?;
    if !m.is_file() || m.len() > FILE_MAX as u64 {
        return None;
    }
    let mut v = Vec::with_capacity(m.len() as usize);
    f.take(FILE_MAX as u64 + 1).read_to_end(&mut v).ok()?;
    (v.len() <= FILE_MAX).then_some(v)
}

pub fn data_write(root: &Path, rel: &str, data: &[u8]) -> bool {
    if data.len() > FILE_MAX {
        return false;
    }
    let Some(p) = data_path(root, rel, false) else { return false };
    let Some(parent) = p.parent() else { return false };
    if std::fs::create_dir_all(parent).is_err() {
        return false;
    }
    // 만든 뒤 다시 본다 (그 사이 심링크로 바꿔치기)
    if data_path(root, rel, false).as_deref() != Some(p.as_path()) || std::fs::symlink_metadata(&p).is_ok_and(|m| !m.file_type().is_file()) {
        return false;
    }
    let tmp = p.with_extension("plugtmp");
    let _ = std::fs::remove_file(&tmp);
    std::fs::write(&tmp, data).and_then(|_| std::fs::rename(&tmp, &p)).is_ok()
}

pub fn data_list(root: &Path, rel: &str) -> Option<String> {
    let p = data_path(root, rel, true)?;
    let mut v: Vec<String> = std::fs::read_dir(&p)
        .ok()?
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let t = e.file_type().ok()?;
            let n = e.file_name().into_string().ok()?;
            if t.is_dir() {
                Some(format!("{n}/"))
            } else if t.is_file() {
                Some(n)
            } else {
                None
            }
        })
        .collect();
    v.sort();
    Some(v.join("\n"))
}

pub fn data_delete(root: &Path, rel: &str) -> bool {
    let Some(p) = data_path(root, rel, false) else { return false };
    std::fs::symlink_metadata(&p).is_ok_and(|m| m.file_type().is_file()) && std::fs::remove_file(&p).is_ok()
}

/// `command` JSON
pub fn parse_command(json: &[u8]) -> Result<(String, CmdMeta), String> {
    let v: serde_json::Value = serde_json::from_slice(json).map_err(|e| format!("명령 JSON: {e}"))?;
    let s = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let name = s("name").to_ascii_lowercase();
    if !crate::v5::event::cmd_name_ok(&name) || crate::v5::event::vanilla_command(&name) || matches!(name.as_str(), "plugins" | "plugin" | "pl" | "version" | "ver" | "about") {
        return Err(format!("명령 이름 `{name}` 은 쓸 수 없다 ([a-z0-9_]{{1,32}}, 정품·내장 이름 금지)"));
    }
    let mut aliases = Vec::new();
    if let Some(a) = v.get("aliases").and_then(|a| a.as_array()) {
        for x in a.iter().filter_map(|x| x.as_str()).take(8) {
            let x = x.to_ascii_lowercase();
            if crate::v5::event::cmd_name_ok(&x) && !crate::v5::event::vanilla_command(&x) && !matches!(x.as_str(), "plugins" | "plugin" | "pl" | "version" | "ver" | "about") && x != name {
                aliases.push(x);
            }
        }
    }
    let node = Some(s("permission")).filter(|n| !n.is_empty());
    if let Some(n) = &node {
        if !perms::node_ok(n) {
            return Err(format!("권한 노드 `{n}` 가 규칙에 안 맞는다"));
        }
    }
    let cut = |t: String| t.chars().take(256).collect::<String>();
    Ok((name, CmdMeta { description: cut(s("description")), usage: cut(s("usage")), aliases, node, deny: Some(cut(s("permission_message"))).filter(|d| !d.is_empty()) }))
}

pub fn link(l: &mut Linker<SState>) {
    use crate::v5::hosttrace::HostLink;
    let m = MODULE;
    l.host(m, "command", |mut c: Caller<'_, SState>, p: i32, n: i32| -> i32 {
        let Some(json) = read(&mut c, p, n, 4096) else { return -1 };
        let (name, meta) = match parse_command(&json) {
            Ok(x) => x,
            Err(e) => {
                eprintln!("[plugin:{}] {e}", c.data().id);
                return -1;
            }
        };
        let st = c.data_mut();
        if st.plugin.is_none() {
            return -1;
        }
        let k = match st.v6.cmds.iter().position(|(x, _)| *x == name) {
            Some(k) => k,
            None => {
                if st.v6.cmds.len() >= crate::v5::event::CMDS_MAX {
                    return -1;
                }
                st.v6.cmds.push((name, 0));
                st.v6.cmds.len() - 1
            }
        };
        st.plugin.as_mut().unwrap().cmds.insert(k as i32, meta);
        k as i32
    })
    .unwrap();
    l.host(m, "has_perm", |mut c: Caller<'_, SState>, eid: i32, p: i32, n: i32| -> i32 {
        let Some(node) = read_str(&mut c, p, n, 96) else { return -1 };
        if eid == -1 {
            return 1;
        }
        let Some(srv) = server(&mut c) else { return -1 };
        let Some(i) = crate::v5::srvdata::pidx(srv, eid) else { return -1 };
        super::has_perm(srv, Some(i), &node) as i32
    })
    .unwrap();
    l.host(m, "schedule", |mut c: Caller<'_, SState>, delay: i32, period: i32, tag: i32| -> i32 {
        match c.data_mut().plugin.as_mut() {
            Some(p) => p.schedule(delay as i64, period as i64, tag),
            None => -1,
        }
    })
    .unwrap();
    l.host(m, "cancel_task", |mut c: Caller<'_, SState>, id: i32| -> i32 {
        match c.data_mut().plugin.as_mut() {
            Some(p) => p.cancel(id) as i32,
            None => -1,
        }
    })
    .unwrap();
    l.host(m, "data_read", |mut c: Caller<'_, SState>, pp: i32, pl: i32, op: i32, cap: i32| -> i32 {
        let Some(rel) = read_str(&mut c, pp, pl, 300) else { return -1 };
        let Some(root) = c.data().plugin.as_ref().map(|p| p.data_dir.clone()) else { return -1 };
        match data_read(&root, &rel) {
            Some(b) => out(&mut c, op, cap, &b),
            None => -1,
        }
    })
    .unwrap();
    l.host(m, "data_write", |mut c: Caller<'_, SState>, pp: i32, pl: i32, dp: i32, dl: i32| -> i32 {
        let Some(rel) = read_str(&mut c, pp, pl, 300) else { return -1 };
        let Some(data) = read(&mut c, dp, dl, FILE_MAX) else { return -1 };
        let Some(root) = c.data().plugin.as_ref().map(|p| p.data_dir.clone()) else { return -1 };
        if data_write(&root, &rel, &data) {
            0
        } else {
            -1
        }
    })
    .unwrap();
    l.host(m, "data_list", |mut c: Caller<'_, SState>, pp: i32, pl: i32, op: i32, cap: i32| -> i32 {
        let Some(rel) = read_str(&mut c, pp, pl, 300) else { return -1 };
        let Some(root) = c.data().plugin.as_ref().map(|p| p.data_dir.clone()) else { return -1 };
        match data_list(&root, &rel) {
            Some(s) => out(&mut c, op, cap, s.as_bytes()),
            None => -1,
        }
    })
    .unwrap();
    l.host(m, "data_delete", |mut c: Caller<'_, SState>, pp: i32, pl: i32| -> i32 {
        let Some(rel) = read_str(&mut c, pp, pl, 300) else { return -1 };
        let Some(root) = c.data().plugin.as_ref().map(|p| p.data_dir.clone()) else { return -1 };
        if data_delete(&root, &rel) {
            0
        } else {
            -1
        }
    })
    .unwrap();
    l.host(m, "kick", |mut c: Caller<'_, SState>, eid: i32, p: i32, n: i32| -> i32 {
        let Some(msg) = read_str(&mut c, p, n, 256) else { return -1 };
        let Some(srv) = server(&mut c) else { return -1 };
        let Some(i) = crate::v5::srvdata::pidx(srv, eid) else { return -1 };
        eprintln!("[isrv] 플러그인 `{}` 가 {} 를 내보냄: {msg}", c.data().id, srv.players[i].name);
        srv.players[i].conn.kick(&msg);
        0
    })
    .unwrap();
    l.host(m, "reply", |mut c: Caller<'_, SState>, p: i32, n: i32| -> i32 {
        let Some(msg) = read_str(&mut c, p, n, 4096) else { return -1 };
        let Some(sender) = crate::v5::event::CUR.with(|e| e.borrow().as_ref().filter(|e| e.kind == crate::v5::event::kind::CMD_RUN).map(|e| e.num(0) as i32)) else { return -1 };
        if sender == -1 {
            super::console_push(msg);
            return 0;
        }
        let Some(srv) = server(&mut c) else { return -1 };
        let Some(i) = crate::v5::srvdata::pidx(srv, sender) else { return -1 };
        crate::cmd::send_json(srv, i, &serde_json::json!({ "text": msg }).to_string());
        0
    })
    .unwrap();
    // ---- isplug2 ---- 서비스 (svc.rs)
    l.host(m, "svc_provide", |mut c: Caller<'_, SState>, p: i32, n: i32, prio: i32| -> i32 {
        let Some(name) = read_str(&mut c, p, n, 64) else { return -1 };
        match c.data_mut().plugin.as_mut() {
            Some(st) => st.provide(&name, prio),
            None => -1,
        }
    })
    .unwrap();
    l.host(m, "svc_withdraw", |mut c: Caller<'_, SState>, p: i32, n: i32| -> i32 {
        let Some(name) = read_str(&mut c, p, n, 64) else { return -1 };
        let Some(st) = c.data_mut().plugin.as_mut() else { return -1 };
        match st.services.iter_mut().find(|(x, _)| *x == name) {
            Some(e) => {
                e.0.clear(); // 자리(서비스 번호)는 남긴다
                1
            }
            None => 0,
        }
    })
    .unwrap();
    l.host(m, "svc_has", |mut c: Caller<'_, SState>, p: i32, n: i32| -> i32 {
        let Some(name) = read_str(&mut c, p, n, 64) else { return -1 };
        if c.data().plugin.is_none() {
            return -1;
        }
        super::svc::has(&name) as i32
    })
    .unwrap();
    l.host(m, "svc_call", |mut c: Caller<'_, SState>, np: i32, nl: i32, mp: i32, ml: i32, bp: i32, bl: i32| -> i32 {
        let (Some(name), Some(method), Some(body)) = (read_str(&mut c, np, nl, 64), read_str(&mut c, mp, ml, 64), read(&mut c, bp, bl, super::svc::BODY_MAX)) else { return super::svc::BAD };
        if c.data().plugin.is_none() {
            return super::svc::BAD;
        }
        let me = c.data().id.clone();
        let srv = c.data().srv;
        let (r, reply) = super::svc::call(&me, srv, &name, &method, &body);
        if let Some(st) = c.data_mut().plugin.as_mut() {
            st.svc_reply = reply;
        }
        r
    })
    .unwrap();
    l.host(m, "svc_reply", |mut c: Caller<'_, SState>, op: i32, cap: i32| -> i32 {
        let Some(b) = c.data().plugin.as_ref().map(|p| p.svc_reply.clone()) else { return -1 };
        out(&mut c, op, cap, &b)
    })
    .unwrap();
    l.host(m, "svc_request", |mut c: Caller<'_, SState>, what: i32, op: i32, cap: i32| -> i32 {
        let Some(q) = c.data().plugin.as_ref().and_then(|p| p.svc_in.as_ref()) else { return -1 };
        let b: Vec<u8> = match what {
            0 => q.method.clone().into_bytes(),
            1 => q.body.clone(),
            2 => q.caller.clone().into_bytes(),
            3 => q.service.clone().into_bytes(),
            _ => return -1,
        };
        out(&mut c, op, cap, &b)
    })
    .unwrap();
    l.host(m, "svc_return", |mut c: Caller<'_, SState>, p: i32, n: i32| -> i32 {
        let Some(b) = read(&mut c, p, n, super::svc::BODY_MAX) else { return -1 };
        match c.data_mut().plugin.as_mut().and_then(|p| p.svc_in.as_mut()) {
            Some(q) => {
                q.reply = b;
                0
            }
            None => -1,
        }
    })
    .unwrap();
}
