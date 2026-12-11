//! 건축 명령: setblock, fill, clone — 정품 be(CommandSetBlock), af(CommandFill), u(CommandClone).
//! clone 은 정품 u.java 도 엔티티(아이템 액자·그림 등)를 옮기지 않는다 — 블록·블록 엔티티(NBT)·
//! 예약 틱(le.getPendingBlockUpdates → adm.b(cj, afh, delay, priority))만 옮긴다 (u.java 65-159).

use crate::nbt::Tag;
use crate::cmd_tr::{err, int_in, ok, s as js, usage};
use crate::server::Server;

/// 블록 이름 → (id, 기본 meta). 정품 i.g(m, s): new jy(s) 로 afh.c 이름표에서만 찾는다 —
/// 숫자 id 는 "minecraft:1" 이 되어 없음 (1.8 명령은 숫자 블록 id 를 안 받는다).
/// jy: ':' 앞이 두 글자 이상이면 그게 이름공간(소문자), 아니면 "minecraft". 뒤쪽 이름은 대소문자 그대로.
pub fn block_arg(s: &str) -> Option<(u16, u8)> {
    let (ns, path) = match s.find(':') {
        Some(k) if k > 1 => (s[..k].to_lowercase(), &s[k + 1..]),
        Some(k) => ("minecraft".to_string(), &s[k + 1..]),
        None => ("minecraft".to_string(), s),
    };
    if ns != "minecraft" {
        // ---- mods v5 2단계 ---- `모드id:이름` (이 세계 번호표에 있는 v5 블록)
        return crate::v5::block::with(|s| s.num(&format!("{ns}:{path}"))).map(|id| (id, 0));
    }
    crate::block::block_by_name(path).map(|id| (id, 0))
}

/// afh.b(String) getBlockFromName (testforblock 이 쓴다): 이름이 없으면 숫자로 — 이름표에 없는 숫자는
/// co(기본값 있는 이름표).a(int) 라 공기, 숫자도 아니면 None
pub fn block_or_id(s: &str) -> Option<(u16, u8)> {
    if let Some(b) = block_arg(s) {
        return Some(b);
    }
    let n: i32 = s.parse().ok()?;
    if (0..=255).contains(&n) && crate::block::row(n as u16).known {
        Some((n as u16, 0))
    } else {
        Some((0, 0))
    }
}

/// i.g 실패: commands.give.block.notFound [jy]
pub(crate) fn block_not_found(v: &str) -> String {
    // ---- 버전 사슬 ---- 1.7.10 CommandBase(z).f/g 는 블록·아이템 모두 commands.give.notFound (1.8 에서 둘로 나뉨)
    let key = if crate::ver::current() == crate::ver::SrvVer::V1_7_10 { "commands.give.notFound" } else { "commands.give.block.notFound" };
    err(key, &[js(crate::cmd_tr::res_loc(v))])
}

fn has_tile(id: u16) -> bool {
    matches!(id, 23 | 25 | 52 | 54 | 61 | 62 | 63 | 68 | 84 | 116 | 117 | 118 | 137 | 138 | 144 | 145 | 146 | 149 | 150 | 154 | 158 | 176)
}

/// 좌표 세 개 (블록 자리). 정품 i.a(m, args, i, false): 보낸 사람 블록 자리(m.c()) 기준, x·z ±3천만·y 0..256 범위 오류는 숫자 오류
fn pos3(srv: &Server, me: Option<usize>, src: (f64, f64, f64), a: &[&str]) -> Result<(i32, i32, i32), String> {
    let base = crate::cmd::block_base(src);
    let _ = (srv, me);
    crate::cmd_tr::block_pos(base, a, 0, false)
}

fn set_state(srv: &mut Server, x: i32, y: i32, z: i32, state: u16, tag: Option<&crate::nbt::Compound>) {
    crate::tile::remove(srv, x, y, z);
    crate::tick::set_block(srv, x, y, z, state);
    if let Some(t) = tag {
        if has_tile(state >> 4) {
            // be: 놓인 블록이 만든 타일(akw)에 x·y·z 를 넣은 dataTag 로 readFromNBT — 태그를 통째로 바꾸지 않는다
            // (예전엔 id 없는 태그로 바꿔 명령 블록이 Command "" 로 돌아갔다)
            crate::tile::read_tag_into(srv, x, y, z, t);
            // PlayerInstance: 블록 변경(S23) 뒤에 타일 갱신 — 먼저 가면 클라는 타일이 없어 버린다 (표지판 글이 다시 들어가야 보이던 것)
            crate::tile::send_update_later(srv, x, y, z);
        }
    }
}

pub fn command(srv: &mut Server, me: Option<usize>, src: (f64, f64, f64), a: &[&str]) -> Option<Vec<String>> {
    let Some(&cmd) = a.first() else { return None };
    let args = &a[1..];
    Some(match cmd {
        "setblock" => {
            if args.len() < 4 {
                return Some(vec![usage("commands.setblock.usage")]);
            }
            // 정품 be.java: ☃.a(n.a.b, 0) — 좌표·블록을 읽기 전에 0
            crate::cmd::set_count(srv, 0, 0);
            let (x, y, z) = match pos3(srv, me, src, args) {
                Ok(p) => p,
                Err(e) => return Some(vec![e]),
            };
            let Some((id, _)) = block_arg(args[3]) else {
                return Some(vec![block_not_found(args[3])]);
            };
            // 정품 a(astring[4], 0, 15)
            let meta = match args.get(4) {
                Some(s) => match int_in(s, 0, 15) {
                    Ok(n) => n as u8,
                    Err(e) => return Some(vec![e]),
                },
                None => 0,
            };
            let handling = args.get(5).copied().unwrap_or("replace");
            // be: 청크가 없으면 outOfWorld — dataTag 읽기보다 먼저
            if !srv.world.is_loaded(x >> 4, z >> 4) {
                return Some(vec![err("commands.setblock.outOfWorld", &[])]);
            }
            // 정품: 타일 블록일 때만 7번째 인자를 dataTag 로 읽는다
            let tag = match args.get(6) {
                Some(_) if has_tile(id) => match crate::snbt::parse(&args[6..].join(" ")) {
                    Ok(c) => Some(c),
                    Err(e) => return Some(vec![err("commands.setblock.tagError", &[js(e)])]),
                },
                _ => None,
            };
            let old = srv.world.get(x, y, z);
            if handling == "destroy" {
                if id == 0 {
                    crate::tick::break_block(srv, x, y, z, None, true); // ---- fin1165 ---- 정품 destroyBlock(pos, true): 플레이어 없음 → 창작 모드 보낸이도 떨굼
                    return Some(vec![ok("commands.setblock.success", &[])]);
                }
                crate::tick::break_block(srv, x, y, z, None, true); // ---- fin1165 ---- 정품 destroyBlock(pos, true): 플레이어 없음 → 창작 모드 보낸이도 떨굼
            } else if handling == "keep" && old >> 4 != 0 {
                return Some(vec![err("commands.setblock.noChange", &[])]);
            }
            let state = (id << 4) | meta as u16;
            if old == state {
                return Some(vec![err("commands.setblock.noChange", &[])]);
            }
            set_state(srv, x, y, z, state, tag.as_ref());
            crate::cmd::set_count(srv, 0, 1);
            vec![ok("commands.setblock.success", &[])]
        }
        "fill" => fill(srv, me, src, args),
        "clone" => clone(srv, me, src, args),
        _ => return None,
    })
}

fn fill(srv: &mut Server, me: Option<usize>, src: (f64, f64, f64), a: &[&str]) -> Vec<String> {
    if a.len() < 7 {
        return vec![usage("commands.fill.usage")];
    }
    // 정품 af.java: ☃.a(n.a.b, 0)
    crate::cmd::set_count(srv, 0, 0);
    let (x1, y1, z1) = match pos3(srv, me, src, &a[0..3]) {
        Ok(p) => p,
        Err(e) => return vec![e],
    };
    let (x2, y2, z2) = match pos3(srv, me, src, &a[3..6]) {
        Ok(p) => p,
        Err(e) => return vec![e],
    };
    let Some((id, _)) = block_arg(a[6]) else {
        return vec![block_not_found(a[6])];
    };
    let meta = match a.get(7) {
        Some(s) => match int_in(s, 0, 15) {
            Ok(n) => n as u8,
            Err(e) => return vec![e],
        },
        None => 0,
    };
    let handling = a.get(8).copied().unwrap_or("replace");
    let (mnx, mxx) = (x1.min(x2), x1.max(x2));
    let (mny, mxy) = (y1.min(y2), y1.max(y2));
    let (mnz, mxz) = (z1.min(z2), z1.max(z2));
    let volume = (mxx - mnx + 1) as i64 * (mxy - mny + 1) as i64 * (mxz - mnz + 1) as i64;
    if volume > 32768 {
        return vec![err("commands.fill.tooManyBlocks", &[js(volume), js(32768)])];
    }
    if mny < 0 || mxy >= 256 {
        return vec![err("commands.fill.outOfWorld", &[])];
    }
    // af: 청크 검사가 dataTag·거르개보다 먼저
    for cx in (mnx >> 4)..=(mxx >> 4) {
        for cz in (mnz >> 4)..=(mxz >> 4) {
            if !srv.world.is_loaded(cx, cz) {
                return vec![err("commands.fill.outOfWorld", &[])];
            }
        }
    }
    // replace 인자 뒤의 거르개 — 정품은 타일 블록이 아닐 때만 (!afh.z())
    let filter = if handling == "replace" && !has_tile(id) && a.len() > 9 {
        match block_arg(a[9]) {
            Some((fid, _)) => Some((fid, a.get(10).and_then(|s| s.parse::<u8>().ok()))),
            None => return vec![block_not_found(a[9])],
        }
    } else {
        None
    };
    let tag = if a.len() >= 10 && id != 0 && has_tile(id) {
        match crate::snbt::parse(&a[9..].join(" ")) {
            Ok(c) => Some(c),
            Err(e) => return vec![err("commands.fill.tagError", &[js(e)])],
        }
    } else {
        None
    };
    let state = (id << 4) | meta as u16;
    let mut n = 0;
    for z in mnz..=mxz {
        for y in mny..=mxy {
            for x in mnx..=mxx {
                let edge = x == mnx || x == mxx || y == mny || y == mxy || z == mnz || z == mxz;
                if (handling == "outline" || handling == "hollow") && !edge {
                    if handling == "hollow" {
                        crate::tile::remove(srv, x, y, z);
                        crate::tick::set_block(srv, x, y, z, 0);
                    }
                    continue;
                }
                let old = srv.world.get(x, y, z);
                if handling == "keep" && old >> 4 != 0 {
                    continue;
                }
                if handling == "destroy" {
                    crate::tick::break_block(srv, x, y, z, None, true); // ---- fin1165 ---- 정품 destroyBlock(pos, true): 플레이어 없음 → 창작 모드 보낸이도 떨굼
                }
                if let Some((fid, fmeta)) = filter {
                    if old >> 4 != fid || fmeta.is_some_and(|m| (old & 15) as u8 != m) {
                        continue;
                    }
                }
                if old == state {
                    continue;
                }
                set_state(srv, x, y, z, state, tag.as_ref());
                n += 1;
            }
        }
    }
    if n <= 0 {
        vec![err("commands.fill.failed", &[])]
    } else {
        crate::cmd::set_count(srv, 0, n);
        vec![ok("commands.fill.success", &[js(n)])]
    }
}

fn clone(srv: &mut Server, me: Option<usize>, src: (f64, f64, f64), a: &[&str]) -> Vec<String> {
    if a.len() < 9 {
        return vec![usage("commands.clone.usage")];
    }
    // 정품 u.java: ☃.a(n.a.b, 0)
    crate::cmd::set_count(srv, 0, 0);
    let (x1, y1, z1) = match pos3(srv, me, src, &a[0..3]) {
        Ok(p) => p,
        Err(e) => return vec![e],
    };
    let (x2, y2, z2) = match pos3(srv, me, src, &a[3..6]) {
        Ok(p) => p,
        Err(e) => return vec![e],
    };
    let (dx, dy, dz) = match pos3(srv, me, src, &a[6..9]) {
        Ok(p) => p,
        Err(e) => return vec![e],
    };
    let (mnx, mxx) = (x1.min(x2), x1.max(x2));
    let (mny, mxy) = (y1.min(y2), y1.max(y2));
    let (mnz, mxz) = (z1.min(z2), z1.max(z2));
    let (ex, ey, ez) = (dx + mxx - mnx, dy + mxy - mny, dz + mxz - mnz);
    let volume = (mxx - mnx + 1) as i64 * (mxy - mny + 1) as i64 * (mxz - mnz + 1) as i64;
    if volume > 32768 {
        return vec![err("commands.clone.tooManyBlocks", &[js(volume), js(32768)])];
    }
    let mask = a.get(9).copied().unwrap_or("replace");
    let mode = a.get(10).copied().unwrap_or("normal");
    let overlap = mnx <= ex && mxx >= dx && mny <= ey && mxy >= dy && mnz <= ez && mxz >= dz;
    if overlap && mode != "force" && mode != "move" {
        return vec![err("commands.clone.noOverlap", &[])];
    }
    if mny < 0 || mxy >= 256 || dy < 0 || ey >= 256 {
        return vec![err("commands.clone.outOfWorld", &[])];
    }
    // u: adm.a(aqe) 원본·목적지 상자 둘 다 청크가 있어야 (mask 읽기보다 먼저)
    for (ax, bx, az, bz) in [(mnx, mxx, mnz, mxz), (dx, ex, dz, ez)] {
        for cx in (ax >> 4)..=(bx >> 4) {
            for cz in (az >> 4)..=(bz >> 4) {
                if !srv.world.is_loaded(cx, cz) {
                    return vec![err("commands.clone.outOfWorld", &[])];
                }
            }
        }
    }
    let filter = if mask == "filtered" {
        if a.len() < 12 {
            return vec![usage("commands.clone.usage")];
        }
        let fid = match block_arg(a[11]) {
            Some((fid, _)) => fid,
            None => return vec![block_not_found(a[11])],
        };
        // u: a(☃[12], 0, 15)
        let fmeta = match a.get(12) {
            Some(s) => match int_in(s, 0, 15) {
                Ok(n) => Some(n as u8),
                Err(e) => return vec![e],
            },
            None => None,
        };
        Some((fid, fmeta))
    } else {
        None
    };
    // 원본 읽기
    let mut blocks: Vec<(i32, i32, i32, u16)> = Vec::new();
    let mut tiles: Vec<(i32, i32, i32, crate::nbt::Compound)> = Vec::new();
    for z in mnz..=mxz {
        for y in mny..=mxy {
            for x in mnx..=mxx {
                let s = srv.world.get(x, y, z);
                if mask == "masked" && s >> 4 == 0 {
                    continue;
                }
                if let Some((fid, fmeta)) = filter {
                    if s >> 4 != fid || fmeta.is_some_and(|m| (s & 15) as u8 != m) {
                        continue;
                    }
                }
                blocks.push((x, y, z, s));
                if let Some(t) = crate::tile::get_nbt(srv, x, y, z) {
                    tiles.push((x, y, z, t));
                }
            }
        }
    }
    // 옮기기 전에 원본 지우기 (move)
    if mode == "move" {
        for &(x, y, z, _) in &blocks {
            crate::tile::remove(srv, x, y, z);
            crate::tick::set_block(srv, x, y, z, 0);
        }
    }
    // 목적지 타일 지우기
    let ox = dx - mnx;
    let oy = dy - mny;
    let oz = dz - mnz;
    for &(x, y, z, _) in &blocks {
        crate::tile::remove(srv, x + ox, y + oy, z + oz);
    }
    let mut n = 0;
    for &(x, y, z, s) in &blocks {
        if srv.world.get(x + ox, y + oy, z + oz) != s {
            crate::tick::set_block(srv, x + ox, y + oy, z + oz, s);
            n += 1;
        }
    }
    for (x, y, z, mut t) in tiles {
        t.set("x", Tag::Int(x + ox));
        t.set("y", Tag::Int(y + oy));
        t.set("z", Tag::Int(z + oz));
        crate::tile::put_nbt(srv, x + ox, y + oy, z + oz, t.clone());
        crate::tile::send_update(srv, x + ox, y + oy, z + oz);
    }
    // 정품 u.java 151-159: 원본 상자 안의 예약 틱을 옮긴 자리로 다시 넣는다
    // (le.a(aqe,false) 는 x/z 로 거르고, 여기서 aqe.b(BlockPos) 로 y 까지 본다)
    for (due, prio, x, y, z, id) in crate::tick::pending_in(mnx, mxx, mnz, mxz) {
        if x >= mnx && x <= mxx && y >= mny && y <= mxy && z >= mnz && z <= mxz {
            crate::tick::schedule_at(x + ox, y + oy, z + oz, id, due, prio);
        }
    }
    if n <= 0 {
        vec![err("commands.clone.failed", &[])]
    } else {
        crate::cmd::set_count(srv, 0, n);
        vec![ok("commands.clone.success", &[js(n)])]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// i.g(m, s): new jy(s) — 숫자 id 는 없음, 한 글자 이름공간은 minecraft, 이름공간은 소문자로
    #[test]
    fn block_arg_is_jy_lookup() {
        assert_eq!(block_arg("stone"), Some((1, 0)));
        assert_eq!(block_arg("minecraft:stone"), Some((1, 0)));
        assert_eq!(block_arg("MINECRAFT:stone"), Some((1, 0)));
        assert_eq!(block_arg("a:stone"), Some((1, 0)));
        assert_eq!(block_arg("1"), None);
        assert_eq!(block_arg("foo:stone"), None);
        assert_eq!(block_arg("Stone"), None);
        assert!(block_not_found("1").contains(r#""with":["minecraft:1"]"#), "{}", block_not_found("1"));
    }

    /// 정품 u.java 151-159: /clone 은 원본 상자 안의 예약 틱을 옮긴 자리로 다시 넣는다.
    /// (le.a(aqe,false) 는 x/z 로 거르고, u 쪽에서 aqe.b(BlockPos) 로 y 까지 본다 — 우선순위·남은 때 그대로)
    #[test]
    fn clone_copies_pending_block_ticks() {
        let mut srv = crate::server::test_server("clone-ticks", 2);
        // 돌 하나 + 그 자리에 예약 틱 (물·모래가 아닌 블록이라 set_block 이 스스로 넣지 않는다)
        srv.world.set(2, 4, 2, 1 << 4);
        let due = srv.tick + 5;
        crate::tick::schedule_at(2, 4, 2, 1 << 4, due, -3);
        let out = command(&mut srv, None, (0.0, 4.0, 0.0), &["clone", "0", "4", "0", "4", "4", "4", "10", "4", "0"]).unwrap();
        assert!(out[0].contains("commands.clone.success"), "{out:?}");
        let p = crate::tick::pending_in(10, 14, 0, 4);
        assert!(p.iter().any(|&(d, prio, x, y, z, id)| x == 12 && y == 4 && z == 2 && id == 1 << 4 && prio == -3 && d == due), "{p:?}");
        // 원본 쪽 예약 틱은 그대로 남는다 (getPendingBlockUpdates(aqe, false))
        assert!(crate::tick::pending_in(0, 4, 0, 4).iter().any(|&(_, _, x, y, z, _)| x == 2 && y == 4 && z == 2));
    }
}
