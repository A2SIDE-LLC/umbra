//! 운영 명령: op/deop, kick, ban/pardon/banlist, whitelist, list, tell/msg/w, me, defaultgamemode, stop.

use crate::perm::{self, BanEntry, OpEntry};
use crate::proto::Out;
use crate::cmd_tr::{direct, err, ok, s as js, tr, usage};
use crate::server::Server;

fn sender_name(srv: &Server, me: Option<usize>) -> String {
    crate::cmd::sender_label(srv, me)
}

/// m.f_(): 플레이어면 wn.f_(), 콘솔이면 글자 "Server", 명령 블록·수레·execute 대상이면 그 이름 (cmd::with_sender)
fn sender_display(srv: &Server, me: Option<usize>) -> serde_json::Value {
    match me {
        Some(i) => crate::cmd_tr::player_display(srv, i),
        None => serde_json::Value::String(crate::cmd::sender_label(srv, None)),
    }
}

pub fn command(srv: &mut Server, me: Option<usize>, a: &[&str]) -> Option<Vec<String>> {
    let Some(&cmd) = a.first() else { return None };
    let rest = &a[1..];
    Some(match cmd {
        "op" => {
            if rest.len() != 1 || rest[0].is_empty() {
                return Some(vec![usage("commands.op.usage")]);
            }
            let Some((uuid, name)) = perm::profile(srv, rest[0]) else {
                return Some(vec![err("commands.op.failed", &[js(rest[0])])]);
            };
            // lx.a(GameProfile) addOp: 레벨 = MinecraftServer.p() (op-permission-level)
            let level = srv.props.op_level;
            if let Some(o) = srv.perms.ops.iter_mut().find(|o| o.name.eq_ignore_ascii_case(&name)) {
                o.level = level;
                o.uuid = uuid;
            } else {
                srv.perms.ops.push(OpEntry { uuid, name: name.clone(), level, bypass: false });
            }
            let dir = srv.level.dir.clone();
            srv.perms.save_ops(&dir);
            // ar: 성공 인자는 입력한 이름 그대로 (☃[0])
            let _ = name;
            vec![ok("commands.op.success", &[js(rest[0])])]
        }
        "deop" => {
            if rest.len() != 1 || rest[0].is_empty() {
                return Some(vec![usage("commands.deop.usage")]);
            }
            let name = rest[0];
            let Some(pos) = srv.perms.ops.iter().position(|o| o.name.eq_ignore_ascii_case(name)) else {
                return Some(vec![err("commands.deop.failed", &[js(name)])]);
            };
            srv.perms.ops.remove(pos);
            let dir = srv.level.dir.clone();
            srv.perms.save_ops(&dir);
            vec![ok("commands.deop.success", &[js(name)])]
        }
        "kick" => {
            if rest.is_empty() || rest[0].len() <= 1 {
                return Some(vec![usage("commands.kick.usage")]);
            }
            let t = match crate::cmd_sel::one_player(srv, me, src_pos(srv, me), rest[0]) {
                Ok(t) => t,
                Err(e) => return Some(vec![e]),
            };
            let name = srv.players[t].name.clone();
            if rest.len() >= 2 {
                let reason = rest[1..].join(" ");
                srv.players[t].conn.kick(&reason);
                vec![ok("commands.kick.success.reason", &[js(&name), js(&reason)])]
            } else {
                srv.players[t].conn.kick("Kicked by an operator.");
                vec![ok("commands.kick.success", &[js(&name)])]
            }
        }
        "ban" => {
            if rest.is_empty() || rest[0].is_empty() {
                return Some(vec![usage("commands.ban.usage")]);
            }
            // r(CommandBan): MinecraftServer.aF().a(이름) — lt(PlayerProfileCache).a(String) 122-150.
            // lt.a(MinecraftServer, String) 84-88: 프로필 조회가 실패해도 **오프라인 모드면**
            // wn.a(GameProfile)(OfflinePlayer UUID) 로 만들어 준다 → 오프라인 서버는 아무 이름이나 밴된다.
            // 온라인 모드에서 조회 실패면 null → commands.ban.failed. perm::profile 이 그대로 한다.
            let Some((uuid, name)) = perm::profile(srv, rest[0]) else {
                return Some(vec![err("commands.ban.failed", &[js(rest[0])])]);
            };
            let reason = if rest.len() >= 2 { rest[1..].join(" ") } else { "Banned by an operator.".to_string() };
            let source = sender_name(srv, me);
            // lx.h().a(md) — ma.a(mb): 같은 프로필 칸이 있으면 새 것으로 바꾼다 (UserList.addEntry: remove 뒤 put)
            srv.perms.bans.retain(|b| !b.name.eq_ignore_ascii_case(&name));
            srv.perms.bans.push(BanEntry { uuid, name: name.clone(), created: perm::fmt_time(crate::level::now_ms()), source, expires: "forever".into(), reason });
            let dir = srv.level.dir.clone();
            srv.perms.save_bans(&dir);
            if let Some(i) = srv.players.iter().position(|p| p.name.eq_ignore_ascii_case(&name)) {
                srv.players[i].conn.kick("You are banned from this server.");
            }
            vec![ok("commands.ban.success", &[js(rest[0])])]
        }
        "pardon" => {
            if rest.len() != 1 || rest[0].is_empty() {
                return Some(vec![usage("commands.unban.usage")]);
            }
            let name = rest[0];
            let Some(pos) = srv.perms.bans.iter().position(|b| b.name.eq_ignore_ascii_case(name)) else {
                return Some(vec![err("commands.unban.failed", &[js(name)])]);
            };
            srv.perms.bans.remove(pos);
            let dir = srv.level.dir.clone();
            srv.perms.save_bans(&dir);
            vec![ok("commands.unban.success", &[js(name)])]
        }
        "banlist" => {
            if rest.first().is_some_and(|s| s.eq_ignore_ascii_case("ips")) {
                let ips: Vec<String> = srv.perms.ip_bans.iter().map(|b| b.ip.clone()).collect();
                // an: commands.banlist.ips [개수] + i.a(Object[]) joinNiceString (글자 성분). QueryResult 는 안 매긴다
                let v: Vec<&str> = ips.iter().map(|s| s.as_str()).collect();
                vec![direct(tr("commands.banlist.ips", &[js(ips.len())])), direct(serde_json::Value::String(crate::cmd::nice_join(&v)))]
            } else {
                let names: Vec<String> = srv.perms.bans.iter().map(|b| b.name.clone()).collect();
                let v: Vec<&str> = names.iter().map(|s| s.as_str()).collect();
                vec![direct(tr("commands.banlist.players", &[js(names.len())])), direct(serde_json::Value::String(crate::cmd::nice_join(&v)))]
            }
        }
        "whitelist" => whitelist(srv, me, rest),
        "list" => {
            // 정품 ao: commands.players.list [인원, 최대] + lx.b(uuids) — ", " 로 잇고 uuids 면 "이름 (UUID)". QueryResult = 인원
            let uuids = rest.first().is_some_and(|s| s.eq_ignore_ascii_case("uuids"));
            let names: Vec<String> = srv
                .players
                .iter()
                .filter(|p| p.joined)
                .map(|p| if uuids { format!("{} ({})", p.name, crate::level::uuid_string(p.uuid)) } else { p.name.clone() })
                .collect();
            srv.stat_query = Some(names.len() as i32);
            vec![direct(tr("commands.players.list", &[js(names.len()), js(srv.max_players())])), direct(serde_json::Value::String(names.join(", ")))]
        }
        "tell" | "msg" | "w" => {
            if rest.len() < 2 {
                return Some(vec![usage("commands.message.usage")]);
            }
            let t = match crate::cmd_sel::one_player(srv, me, src_pos(srv, me), rest[0]) {
                Ok(t) => t,
                Err(e) => return Some(vec![e]),
            };
            if Some(t) == me {
                // ap: cd("commands.message.sameTarget") — 빨강
                return Some(vec![err("commands.message.sameTarget", &[])]);
            }
            let who = sender_name(srv, me);
            let text = rest[1..].join(" ");
            // ap: [보낸이 f_(), 내용] / [받는이 f_(), 내용] — 플레이어 f_() 는 클릭·호버 붙은 이름 성분, 콘솔은 글자 "Server"
            let who_c = sender_display(srv, me);
            let incoming = serde_json::json!({"translate": "commands.message.display.incoming", "with": [who_c, text.clone()], "color": "gray", "italic": true}).to_string();
            let mut o = Out::id(0x02);
            // ---- iscmd2 ---- 받는 쪽도 addChatMessage → 위치 1
            o.string(&incoming).i8(1);
            srv.players[t].conn.send(o);
            // ap: 보낸 사람에게도 같은 모양(회색 기울임)으로 commands.message.display.outgoing
            let outgoing = serde_json::json!({"translate": "commands.message.display.outgoing", "with": [crate::cmd_tr::player_display(srv, t), text], "color": "gray", "italic": true}).to_string();
            let mut q = Out::id(0x02);
            q.string(&outgoing).i8(1);
            match me {
                Some(i) => srv.players[i].conn.send(q),
                None => eprintln!("[isrv] {who} whispers to {}: {}", srv.players[t].name, rest[1..].join(" ")),
            }
            vec![]
        }
        "me" => {
            if rest.is_empty() {
                return Some(vec![usage("commands.me.usage")]);
            }
            // aa: chat.type.emote [보낸이 f_(), 내용] — 내용은 getChatComponentFromNthArg 꼴 (iscmd2)
            let who = sender_display(srv, me);
            srv.chat_all_json(&serde_json::json!({"translate": "chat.type.emote", "with": [who, crate::cmd::nth_arg_comp(rest)]}).to_string());
            vec![]
        }
        "defaultgamemode" => {
            // y (ah 를 물려받음): 모드 읽기는 ah.h — 잘못이면 숫자 오류
            let Some(arg) = rest.first() else {
                return Some(vec![usage("commands.defaultgamemode.usage")]);
            };
            let m = match crate::cmd::mode_arg(arg) {
                Ok(m) => m,
                Err(e) => return Some(vec![e]),
            };
            srv.level.data.set("GameType", crate::nbt::Tag::Int(m));
            // y.a(adp.a): MinecraftServer.ax() (force-gamemode, 통합 서버는 거짓) 일 때만 모두의 모드를 바꾸고 낙하 거리 0
            if srv.props.force_gamemode {
                for i in 0..srv.players.len() {
                    srv.set_mode(i, m);
                    srv.players[i].fall = 0.0;
                }
            }
            vec![ok("commands.defaultgamemode.success", &[tr(&format!("gameMode.{}", ["survival", "creative", "adventure", "spectator"][m as usize]), &[])])]
        }
        "stop" => {
            srv.stop_requested = true;
            // bl: 세계가 있으면 commands.stop.start
            vec![ok("commands.stop.start", &[])]
        }
        _ => return None,
    })
}

fn src_pos(srv: &Server, me: Option<usize>) -> (f64, f64, f64) {
    me.map(|i| (srv.players[i].x, srv.players[i].y, srv.players[i].z)).unwrap_or_else(|| {
        let (x, y, z) = srv.level.spawn();
        (x as f64 + 0.5, y as f64, z as f64 + 0.5)
    })
}

fn whitelist(srv: &mut Server, me: Option<usize>, a: &[&str]) -> Vec<String> {
    let Some(&sub) = a.first() else {
        return vec![usage("commands.whitelist.usage")];
    };
    match sub {
        "on" => {
            srv.perms.whitelist_on = true;
            // kn.a(boolean): server.properties 의 white-list 도 고쳐 쓴다 (전용 서버)
            srv.props.set("white-list", "true");
            vec![ok("commands.whitelist.enabled", &[])]
        }
        "off" => {
            srv.perms.whitelist_on = false;
            srv.props.set("white-list", "false");
            vec![ok("commands.whitelist.disabled", &[])]
        }
        "list" => {
            let names: Vec<String> = srv.perms.whitelist.iter().map(|(_, n)| n.clone()).collect();
            // 정품 lx.q() = atm.f(): playerdata/*.dat 개수 ("seen")
            let seen = std::fs::read_dir(srv.level.dir.join("playerdata"))
                .map(|d| d.flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".dat")).count())
                .unwrap_or(0);
            let v: Vec<&str> = names.iter().map(|s| s.as_str()).collect();
            vec![direct(tr("commands.whitelist.list", &[js(names.len()), js(seen)])), direct(serde_json::Value::String(crate::cmd::nice_join(&v)))]
        }
        "add" => {
            if a.len() < 2 {
                return vec![usage("commands.whitelist.add.usage")];
            }
            let Some((uuid, name)) = perm::profile(srv, a[1]) else {
                return vec![err("commands.whitelist.add.failed", &[js(a[1])])];
            };
            if !srv.perms.whitelisted(&name) {
                srv.perms.whitelist.push((uuid, name.clone()));
                let dir = srv.level.dir.clone();
                srv.perms.save_whitelist(&dir);
            }
            let _ = name;
            vec![ok("commands.whitelist.add.success", &[js(a[1])])]
        }
        "remove" => {
            if a.len() < 2 {
                return vec![usage("commands.whitelist.remove.usage")];
            }
            let name = a[1];
            let Some(pos) = srv.perms.whitelist.iter().position(|(_, n)| n.eq_ignore_ascii_case(name)) else {
                return vec![err("commands.whitelist.remove.failed", &[js(name)])];
            };
            srv.perms.whitelist.remove(pos);
            let dir = srv.level.dir.clone();
            srv.perms.save_whitelist(&dir);
            vec![ok("commands.whitelist.remove.success", &[js(name)])]
        }
        "reload" => {
            // lx.a() 는 빈 함수, kn.a() (전용) 만 whitelist.json 을 다시 읽는다
            if srv.props.dedicated {
                let dir = srv.level.dir.clone();
                let p = perm::load(&dir);
                srv.perms.whitelist = p.whitelist;
            }
            let _ = me;
            vec![ok("commands.whitelist.reloaded", &[])]
        }
        // bw: 모르는 하위 명령은 아무 말 없이 끝난다
        _ => vec![],
    }
}

/// 접속 거부 사유 (정품 lx.a(SocketAddress, GameProfile)). None = 통과
pub fn login_denied(srv: &Server, uuid: u128, name: &str, ip: &str) -> Option<String> {
    let on = srv.online_mode();
    if let Some(b) = srv.perms.ip_banned(ip) {
        let mut s = format!("You are banned from this server!\nReason: {}", b.reason);
        if b.expires != "forever" {
            s.push_str(&format!("\nYour ban will be removed on {}", b.expires));
        }
        return Some(s);
    }
    if let Some(b) = srv.perms.banned_of(uuid, name, on) {
        let mut s = format!("You are banned from this server!\nReason: {}", b.reason);
        if b.expires != "forever" {
            s.push_str(&format!("\nYour ban will be removed on {}", b.expires));
        }
        return Some(s);
    }
    if srv.perms.whitelist_on && !srv.perms.whitelisted_of(uuid, name, on) && srv.perms.op_of(uuid, name, on).is_none() && srv.integrated_host() != Some(name) {
        return Some("You are not white-listed on this server!".into());
    }
    None
}

/// 정품 lf.a(int level, String cmd): -1 = 명령을 못 쓰는 사람.
/// op 목록에 있으면 그 레벨, 없으면 서버 op-permission-level(정품 기본 4).
pub fn op_level(srv: &Server, i: usize) -> i32 {
    if !srv.is_op(i) {
        return -1;
    }
    if let Some(o) = srv.perms.op_of(srv.players[i].uuid, &srv.players[i].name, srv.online_mode()) {
        return o.level.clamp(0, 4);
    }
    // lf.a(int, String): op 목록에 없으면 MinecraftServer.p() (op-permission-level, 통합 4)
    srv.props.op_level
}
