//! 세계 경계 (정품 ams WorldBorder + hg S44 World Border). 명령 /worldborder.
//! 정품과 다른 점: 경계 밖 피해(1초마다 damageAmount)와 경계 사이 이동 제한은 아직 없다.
//! 피해량·완충(buffer)은 값만 저장하고 클라에 보내지 않는다 (정품도 S44 로 안 보낸다).

use crate::cmd_tr as tr;
use crate::proto::Out;
use crate::server::Server;

#[derive(Clone, Debug)]
pub struct WorldBorder {
    /// 지금 크기 (한 변)
    pub size: f64,
    /// 늘어나는 중이면 시작 크기와 끝 크기
    pub from: f64,
    pub target: f64,
    /// 늘어나는 데 걸리는 시간 (ms), 0 = 즉시
    pub ms: i64,
    pub started: i64,
    pub center_x: f64,
    pub center_z: f64,
    pub damage: f64,
    pub buffer: f64,
    pub warning_time: i32,
    pub warning_dist: i32,
    /// ams.h portal teleport boundary — le 생성자가 MinecraftServer.aI() (max-world-size) 로 정한다
    pub limit: i32,
}

impl Default for WorldBorder {
    fn default() -> Self {
        WorldBorder { size: 6.0e7, from: 6.0e7, target: 6.0e7, ms: 0, started: 0, center_x: 0.0, center_z: 0.0, damage: 0.2, buffer: 5.0, warning_time: 15, warning_dist: 5, limit: 29999984 }
    }
}

impl WorldBorder {
    /// ams.h(): 늘어나는 중이면 지금 크기
    pub fn current(&self) -> f64 {
        if self.ms <= 0 {
            return self.target;
        }
        let now = crate::level::now_ms();
        let t = (now - self.started) as f64 / self.ms as f64;
        if t >= 1.0 {
            self.target
        } else if t <= 0.0 {
            self.from
        } else {
            self.from + (self.target - self.from) * t
        }
    }
    pub fn set_size(&mut self, v: f64) {
        self.size = v;
        self.from = v;
        self.target = v;
        self.ms = 0;
        self.started = 0;
    }
    pub fn lerp(&mut self, old: f64, new: f64, ms: i64) {
        self.from = old;
        self.target = new;
        self.ms = ms;
        self.started = crate::level::now_ms();
    }
    /// ams.i(): 늘어나는 중이면 끝까지 남은 ms, 아니면 0
    pub fn remaining_ms(&self) -> i64 {
        if self.from == self.target {
            return 0;
        }
        self.started + self.ms - crate::level::now_ms()
    }
    /// ams.b()/c()/d()/e(): 지금 크기 기준 경계 네 변 (minX, maxX, minZ, maxZ).
    /// ±portalBoundary(29999984) 로 자른다.
    pub fn bounds(&self) -> (f64, f64, f64, f64) {
        let h = self.current() / 2.0;
        let l = self.limit as f64;
        let minx = (self.center_x - h).max(-l);
        let maxx = (self.center_x + h).min(l);
        let minz = (self.center_z - h).max(-l);
        let maxz = (self.center_z + h).min(l);
        (minx, maxx, minz, maxz)
    }
    /// ams.a(pk) = b(pk.s, pk.u): 경계까지의 거리 (밖이면 음수)
    pub fn distance(&self, x: f64, z: f64) -> f64 {
        let (minx, maxx, minz, maxz) = self.bounds();
        let d2 = z - minz;
        let d3 = maxz - z;
        let d4 = x - minx;
        let d5 = maxx - x;
        let mut d6 = d4.min(d5);
        d6 = d6.min(d2);
        d6.min(d3)
    }
    /// ams.a(cj) contains(BlockPos): x + 1 > minX && x < maxX && z + 1 > minZ && z < maxZ
    pub fn contains_block(&self, x: i32, z: i32) -> bool {
        let (bx0, bx1, bz0, bz1) = self.bounds();
        x as f64 + 1.0 > bx0 && (x as f64) < bx1 && z as f64 + 1.0 > bz0 && (z as f64) < bz1
    }
    /// ams.a(aug): 상자가 경계 안쪽과 겹치나
    pub fn intersects(&self, minx: f64, maxx: f64, minz: f64, maxz: f64) -> bool {
        let (bx0, bx1, bz0, bz1) = self.bounds();
        maxx > bx0 && minx < bx1 && maxz > bz0 && minz < bz1
    }
}

/// level.dat 의 Border* 칸 (정품 WorldBorder 저장)
pub fn load(level: &crate::level::Level) -> WorldBorder {
    let d = &level.data;
    let mut b = WorldBorder::default();
    if d.has("BorderCenterX") {
        b.center_x = d.float("BorderCenterX");
    }
    if d.has("BorderCenterZ") {
        b.center_z = d.float("BorderCenterZ");
    }
    if d.has("BorderSize") {
        b.size = d.float("BorderSize");
        b.target = b.size;
        b.from = b.size;
    }
    if d.has("BorderDamagePerBlock") {
        b.damage = d.float("BorderDamagePerBlock");
    }
    if d.has("BorderSafeZone") {
        b.buffer = d.float("BorderSafeZone");
    }
    if d.has("BorderWarningBlocks") {
        b.warning_dist = d.int("BorderWarningBlocks") as i32;
    }
    if d.has("BorderWarningTime") {
        b.warning_time = d.int("BorderWarningTime") as i32;
    }
    if d.has("BorderSizeLerpTarget") {
        b.target = d.float("BorderSizeLerpTarget");
    }
    b
}

pub fn store(level: &mut crate::level::Level, b: &WorldBorder) {
    use crate::nbt::Tag;
    level.data.set("BorderCenterX", Tag::Double(b.center_x));
    level.data.set("BorderCenterZ", Tag::Double(b.center_z));
    level.data.set("BorderSize", Tag::Double(b.target));
    level.data.set("BorderSizeLerpTarget", Tag::Double(b.target));
    level.data.set("BorderSizeLerpTime", Tag::Long(0));
    level.data.set("BorderSafeZone", Tag::Double(b.buffer));
    level.data.set("BorderDamagePerBlock", Tag::Double(b.damage));
    level.data.set("BorderWarningBlocks", Tag::Int(b.warning_dist));
    level.data.set("BorderWarningTime", Tag::Int(b.warning_time));
}

pub fn packet_init(b: &WorldBorder) -> Out {    let mut o = Out::id(0x44);
    o.varint(3);
    o.f64(b.center_x).f64(b.center_z);
    o.f64(b.size).f64(b.target);
    o.varlong(b.ms); // hg: ☃.b(this.g) = writeVarLong
    o.varint(b.limit); // portal boundary — ams.h (max-world-size)
    o.varint(b.warning_time).varint(b.warning_dist);
    o
}

fn packet_set(b: &WorldBorder, action: i32) -> Out {
    let mut o = Out::id(0x44);
    o.varint(action);
    match action {
        0 => {
            o.f64(b.target);
        }
        1 => {
            o.f64(b.from).f64(b.target).varlong(b.ms);
        }
        2 => {
            o.f64(b.center_x).f64(b.center_z);
        }
        4 => {
            o.varint(b.warning_time);
        }
        5 => {
            o.varint(b.warning_dist);
        }
        _ => {}
    }
    o
}

pub fn send_to(srv: &Server, i: usize) {
    srv.players[i].conn.send(packet_init(&srv.border));
}

pub fn broadcast(srv: &Server, action: i32) {
    srv.broadcast(packet_set(&srv.border, action));
}

/// /worldborder — 정품 bx(CommandWorldBorder). 하위 명령 이름은 equals (대소문자 구분).
pub fn command(srv: &mut Server, me: Option<usize>, a: &[&str]) -> Vec<String> {
    match command_r(srv, me, a) {
        Ok(v) => v,
        Err(e) => vec![e],
    }
}

/// i.a(String, long min, long max): Long.parseLong → num.invalid, 범위 밖 num.tooSmall/tooBig
fn long_in(s: &str, min: i64, max: i64) -> Result<i64, String> {
    let v: i64 = s.parse().map_err(|_| tr::num_invalid(s))?;
    if v < min {
        return Err(tr::too_small(v, min));
    }
    if v > max {
        return Err(tr::too_big(v, max));
    }
    Ok(v)
}

fn f1(v: f64) -> serde_json::Value {
    tr::s(crate::cmd::jfixed(v, 1))
}

/// set·add 의 끝: 시간이 있으면 ams.a(old, new, ms) 로 천천히, 아니면 ams.a(new)
fn resize(srv: &mut Server, old: f64, new: f64, ms: i64) -> String {
    if ms > 0 {
        srv.border.lerp(old, new, ms);
        broadcast(srv, 1);
        let key = if old > new { "commands.worldborder.setSlowly.shrink.success" } else { "commands.worldborder.setSlowly.grow.success" };
        tr::ok(key, &[f1(new), f1(old), tr::s(ms / 1000)])
    } else {
        srv.border.set_size(new);
        broadcast(srv, 0);
        tr::ok("commands.worldborder.set.success", &[f1(new), f1(old)])
    }
}

fn command_r(srv: &mut Server, me: Option<usize>, a: &[&str]) -> Result<Vec<String>, String> {
    // m.c() = 보낸 사람의 블록 좌표 (center 는 여기에 +0.5 한 값을 기준으로 ~ 를 푼다)
    let base = me.map(|i| (srv.players[i].x.floor(), srv.players[i].z.floor())).unwrap_or((0.0, 0.0));
    if a.is_empty() {
        return Err(tr::usage("commands.worldborder.usage"));
    }
    const MAX_SECS: i64 = 9223372036854775;
    match a[0] {
        "set" => {
            if a.len() != 2 && a.len() != 3 {
                return Err(tr::usage("commands.worldborder.set.usage"));
            }
            // ams.j() 목표 크기 (늘어나는 중이면 지금 크기가 아니다)
            let old = srv.border.target;
            let v = tr::dbl_in(a[1], 1.0, 6.0e7)?;
            let ms = if a.len() > 2 { long_in(a[2], 0, MAX_SECS)? * 1000 } else { 0 };
            Ok(vec![resize(srv, old, v, ms)])
        }
        "add" => {
            if a.len() != 2 && a.len() != 3 {
                return Err(tr::usage("commands.worldborder.add.usage"));
            }
            // ams.h() 지금 크기, 새 시간 = ams.i() 남은 시간 + 인자
            let old = srv.border.current();
            let v = old + tr::dbl_in(a[1], -old, 6.0e7 - old)?;
            let ms = srv.border.remaining_ms() + if a.len() > 2 { long_in(a[2], 0, MAX_SECS)? * 1000 } else { 0 };
            Ok(vec![resize(srv, old, v, ms)])
        }
        "center" => {
            if a.len() != 3 {
                return Err(tr::usage("commands.worldborder.center.usage"));
            }
            // b(cj.n() + 0.5, arg, true) = i.b(.., -30000000, 30000000, true)
            let x = tr::coord_b(base.0 + 0.5, a[1], -30000000, 30000000, true)?;
            let z = tr::coord_b(base.1 + 0.5, a[2], -30000000, 30000000, true)?;
            srv.border.center_x = x;
            srv.border.center_z = z;
            broadcast(srv, 2);
            Ok(vec![tr::ok("commands.worldborder.center.success", &[tr::s(crate::cmd::jnum(x)), tr::s(crate::cmd::jnum(z))])])
        }
        "damage" => {
            if a.len() < 2 {
                return Err(tr::usage("commands.worldborder.damage.usage"));
            }
            match a[1] {
                "buffer" => {
                    if a.len() != 3 {
                        return Err(tr::usage("commands.worldborder.damage.buffer.usage"));
                    }
                    let v = tr::dbl_in(a[2], 0.0, f64::MAX)?;
                    let old = srv.border.buffer;
                    srv.border.buffer = v;
                    Ok(vec![tr::ok("commands.worldborder.damage.buffer.success", &[f1(v), f1(old)])])
                }
                "amount" => {
                    if a.len() != 3 {
                        return Err(tr::usage("commands.worldborder.damage.amount.usage"));
                    }
                    let v = tr::dbl_in(a[2], 0.0, f64::MAX)?;
                    let old = srv.border.damage;
                    srv.border.damage = v;
                    Ok(vec![tr::ok("commands.worldborder.damage.amount.success", &[tr::s(crate::cmd::jfixed(v, 2)), tr::s(crate::cmd::jfixed(old, 2))])])
                }
                // 정품은 다른 이름이면 아무 말 없이 끝 (성공)
                _ => Ok(vec![]),
            }
        }
        "warning" => {
            if a.len() < 2 {
                return Err(tr::usage("commands.worldborder.warning.usage"));
            }
            // a(args[2], 0) 이 길이 검사보다 먼저 — 인자가 모자라면 ArrayIndexOutOfBounds → j.a 의 catch Throwable
            if a.len() < 3 {
                return Err(tr::err("commands.generic.exception", &[]));
            }
            let v = tr::int_in(a[2], 0, i32::MAX)?;
            match a[1] {
                "time" => {
                    if a.len() != 3 {
                        return Err(tr::usage("commands.worldborder.warning.time.usage"));
                    }
                    let old = srv.border.warning_time;
                    srv.border.warning_time = v;
                    broadcast(srv, 4);
                    Ok(vec![tr::ok("commands.worldborder.warning.time.success", &[tr::s(v), tr::s(old)])])
                }
                "distance" => {
                    if a.len() != 3 {
                        return Err(tr::usage("commands.worldborder.warning.distance.usage"));
                    }
                    let old = srv.border.warning_dist;
                    srv.border.warning_dist = v;
                    broadcast(srv, 5);
                    Ok(vec![tr::ok("commands.worldborder.warning.distance.success", &[tr::s(v), tr::s(old)])])
                }
                _ => Ok(vec![]),
            }
        }
        "get" => {
            // ns.c(d + 0.5) = floor, 결과는 sender.a(fb) 직접
            let d = srv.border.current();
            srv.stat_query = Some((d + 0.5).floor() as i32);
            Ok(vec![tr::direct(tr::tr("commands.worldborder.get.success", &[tr::s(crate::cmd::jfixed(d, 0))]))])
        }
        _ => Err(tr::usage("commands.worldborder.usage")),
    }
}

#[cfg(test)]
mod tr_tests {
    /// bx: String.format 인자, long 범위, center 의 정수 +0.5, warning 인자 모자람 = generic.exception
    #[test]
    fn worldborder_uses_vanilla_keys() {
        let mut srv = crate::server::test_server("wbtr", 2);
        let run = |srv: &mut crate::server::Server, l: &str| crate::cmd::run_at_perm(srv, None, None, l, (0.5, 4.0, 0.5));
        let o = run(&mut srv, "worldborder set 0.5");
        assert!(o[0].contains(r#""commands.generic.double.tooSmall","with":["0.5","1.0"]"#), "{o:?}");
        let o = run(&mut srv, "worldborder set 100 9223372036854776");
        assert!(o[0].contains(r#""commands.generic.num.tooBig","with":["9223372036854776","9223372036854775"]"#), "{o:?}");
        let o = run(&mut srv, "worldborder set 100.25");
        assert!(o[0].contains(r#""commands.worldborder.set.success","with":["100.3","60000000.0"]"#), "%.1f HALF_UP {o:?}");
        let o = run(&mut srv, "worldborder set 50 10");
        assert!(o[0].contains(r#""commands.worldborder.setSlowly.shrink.success","with":["50.0","100.3","10"]"#), "{o:?}");
        let o = run(&mut srv, "worldborder center 3 ~2.5");
        assert!(o[0].contains(r#""commands.worldborder.center.success","with":["3.5","3.0"]"#), "{o:?}");
        let o = run(&mut srv, "worldborder damage amount 0.125");
        assert!(o[0].contains(r#""commands.worldborder.damage.amount.success","with":["0.13","0.20"]"#), "{o:?}");
        let o = run(&mut srv, "worldborder warning time");
        assert!(o[0].contains("commands.generic.exception"), "{o:?}");
        let o = run(&mut srv, "worldborder warning time -1");
        assert!(o[0].contains(r#""commands.generic.num.tooSmall","with":["-1","0"]"#), "{o:?}");
        let o = run(&mut srv, "worldborder Set 5");
        assert!(o[0].contains("commands.worldborder.usage"), "equals 는 대소문자 구분 {o:?}");
        let o = run(&mut srv, "worldborder get");
        assert!(o[0].starts_with("\u{1}D") && o[0].contains("commands.worldborder.get.success"), "{o:?}");
    }

    #[test]
    fn jfixed_is_java_formatter() {
        use crate::cmd::jfixed;
        assert_eq!(jfixed(0.15, 1), "0.2");
        assert_eq!(jfixed(2.5, 0), "3");
        assert_eq!(jfixed(6.0e7, 1), "60000000.0");
        assert_eq!(jfixed(0.2, 2), "0.20");
        assert_eq!(jfixed(9.96, 1), "10.0");
        assert_eq!(jfixed(-1.25, 1), "-1.3");
        assert_eq!(jfixed(1.0e-7, 2), "0.00");
    }
}

#[cfg(test)]
mod s44_tests {
    use super::*;

    /// hg.b(em) 액션 3: 2 VarInt(id·액션) + double 4개 + VarLong(시간) + VarInt 3개.
    /// 정품 클라가 "found 7 bytes extra" 로 끊던 원인(시간을 long 8바이트로 씀) 재발 방지.
    #[test]
    fn s44_init_matches_vanilla_layout() {
        let b = WorldBorder::default();
        let o = packet_init(&b);
        // 0x44, 3, 4×f64, varlong(0)=1, varint(29999984)=4, varint(15)=1, varint(5)=1
        let vl = |v: i32| { let mut x = crate::proto::Out::default(); x.varint(v); x.0.len() };
        let want = 1 + 1 + 32 + 1 + 4 + vl(b.warning_time) + vl(b.warning_dist);
        assert_eq!(o.0.len(), want);
    }
}
