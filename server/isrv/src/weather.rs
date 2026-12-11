//! 날씨 (정품 adm.p updateWeather · le.p WorldServer.updateWeather · adm.C 처음 세기 · lx.b 접속 때 날씨 알림).
//!
//! 세 시계(clearWeatherTime·rainTime·thunderTime)를 level.dat 에 그대로 두고, 비·천둥 세기(adm.o/p, adm.q/r)를
//! 틱마다 0.01 씩 움직인다. 세기가 바뀌면 그 차원 사람에게 S2B 7/8, 비가 오는지(S(): 세기 > 0.2)가 바뀌면
//! **모든 차원** 사람에게 S2B 1(시작)/2(그침) + 7 + 8 (정품 `ap().a(packet)` 은 차원을 가리지 않는다).
//!
//! 정품처럼 하늘 없는 차원(네더·엔드 — WorldProvider.o() hasNoSky)은 adm.p 본문을 건너뛴다. 다만 세계를 열 때
//! adm.C() 가 (공유 WorldInfo 가) 비 오는 중이면 세기를 1 로 두므로, 그때 열린 네더·엔드는 세기 1 로 남는다(정품 그대로).
//!
//! 난수: 정품은 세계 Random(adm.s, 시드 없음). isrv 는 차원마다 도는 몹 난수(`srv.mobs.rng()`)를 세계 난수로 쓴다.

use crate::nbt::Tag;
use crate::proto::Out;
use crate::server::Server;

/// 차원마다 하나 (dim.rs Here.weather)
#[derive(Clone, Debug, Default)]
pub struct Weather {
    /// adm.o prevRainingStrength
    pub prev_rain: f32,
    /// adm.p rainingStrength
    pub rain: f32,
    /// adm.q prevThunderingStrength
    pub prev_thunder: f32,
    /// adm.r thunderingStrength
    pub thunder: f32,
    /// adm.m updateLCG (`new Random().nextInt()` 로 시작) — 무작위 틱·번개·얼음 자리 고르기
    pub lcg: i32,
    /// adm.L ambientTickCountdown (동굴 소리)
    pub mood: i32,
    /// 처음 세기를 잡았나 (adm.C — 세계 생성자)
    pub inited: bool,
    /// adm.I skylightSubtracted (le.c 가 날씨 뒤에 adm.a(1.0F) 로 다시 잰다)
    pub sky_sub: i32,
}

/// adm.C() + adm.m 첫 값 + adm.L 첫 값(`s.nextInt(12000)`) — 세계가 처음 틱하기 전에 한 번
pub fn ensure(srv: &mut Server) {
    if srv.dims.here.weather.inited {
        return;
    }
    let lcg = srv.mobs.rng().next_int();
    // adm 필드 초기화: L = this.s.nextInt(12000)
    let mood = srv.mobs.rng().next_int_n(12000);
    let raining = srv.level.data.boolean("raining");
    let thundering = srv.level.data.boolean("thundering");
    let w = &mut srv.dims.here.weather;
    w.inited = true;
    w.lcg = lcg;
    w.mood = mood;
    if raining {
        w.rain = 1.0;
        if thundering {
            w.thunder = 1.0;
        }
    }
}

/// adm.j(1.0F) getRainStrength(1) = o + (p − o)
pub fn rain_strength(srv: &Server) -> f32 {
    let w = &srv.dims.here.weather;
    w.prev_rain + (w.rain - w.prev_rain)
}

/// adm.h(1.0F) getThunderStrength(1) = (q + (r − q)) × j(1)
pub fn thunder_strength(srv: &Server) -> f32 {
    let w = &srv.dims.here.weather;
    (w.prev_thunder + (w.thunder - w.prev_thunder)) * rain_strength(srv)
}

/// adm.S() isRaining
pub fn is_raining(srv: &Server) -> bool {
    rain_strength(srv) > 0.2
}

/// adm.R() isThundering
pub fn is_thundering(srv: &Server) -> bool {
    thunder_strength(srv) as f64 > 0.9
}

/// adm.m 다음 값 (this.m = this.m * 3 + 1013904223) 을 돌려준다
pub fn next_lcg(srv: &mut Server) -> i32 {
    let w = &mut srv.dims.here.weather;
    w.lcg = w.lcg.wrapping_mul(3).wrapping_add(1013904223);
    w.lcg
}

fn int(srv: &Server, k: &str) -> i32 {
    srv.level.data.int(k) as i32
}

fn set_int(srv: &mut Server, k: &str, v: i32) {
    srv.level.data.set(k, Tag::Int(v));
}

fn set_bool(srv: &mut Server, k: &str, v: bool) {
    srv.level.data.set(k, Tag::Byte(v as i8));
}

fn gm(reason: u8, v: f32) -> Out {
    let mut o = Out::id(0x2B);
    o.u8(reason).f32(v);
    o
}

/// 모든 차원의 플레이어에게 (정품 lx.a(ff) sendPacketToAllPlayers)
fn send_all_dims(srv: &Server, o: &Out) {
    for p in crate::dim::all_players(srv) {
        if p.joined {
            p.conn.send_raw(o.0.clone());
        }
    }
}

/// le.p(): 틱마다 (le.c 의 super.c() → adm.c() → p())
pub fn tick(srv: &mut Server) {
    ensure(srv);
    let was = is_raining(srv);
    // adm.p(): !t.o() (하늘 있는 차원) && !D (서버)
    // ---- fix12s-core ---- 1.12 amu.t(): 세 시계는 규칙 doWeatherCycle 이 참일 때만 (세기 0.01 걸음은 늘) — audit712 #32. 1.8.9 서버엔 규칙이 없다
    let cycle = !crate::ver::current().v19() || srv.level.rule_bool("doWeatherCycle");
    if srv.world.dim == 0 {
        if cycle {
            let clear = int(srv, "clearWeatherTime");
            if clear > 0 {
                set_int(srv, "clearWeatherTime", clear - 1);
                let t = if srv.level.data.boolean("thundering") { 1 } else { 2 };
                set_int(srv, "thunderTime", t);
                let r = if srv.level.data.boolean("raining") { 1 } else { 2 };
                set_int(srv, "rainTime", r);
            }
            let thunder_time = int(srv, "thunderTime");
            if thunder_time <= 0 {
                let v = if srv.level.data.boolean("thundering") { srv.mobs.rng().next_int_n(12000) + 3600 } else { srv.mobs.rng().next_int_n(168000) + 12000 };
                set_int(srv, "thunderTime", v);
            } else {
                set_int(srv, "thunderTime", thunder_time - 1);
                if thunder_time - 1 <= 0 {
                    let t = srv.level.data.boolean("thundering");
                    set_bool(srv, "thundering", !t);
                }
            }
        }
        let thundering = srv.level.data.boolean("thundering");
        let w = &mut srv.dims.here.weather;
        w.prev_thunder = w.thunder;
        w.thunder = if thundering { (w.thunder as f64 + 0.01) as f32 } else { (w.thunder as f64 - 0.01) as f32 };
        w.thunder = w.thunder.clamp(0.0, 1.0);
        if cycle {
            let rain_time = int(srv, "rainTime");
            if rain_time <= 0 {
                let v = if srv.level.data.boolean("raining") { srv.mobs.rng().next_int_n(12000) + 12000 } else { srv.mobs.rng().next_int_n(168000) + 12000 };
                set_int(srv, "rainTime", v);
            } else {
                set_int(srv, "rainTime", rain_time - 1);
                if rain_time - 1 <= 0 {
                    let r = srv.level.data.boolean("raining");
                    set_bool(srv, "raining", !r);
                }
            }
        }
        let raining = srv.level.data.boolean("raining");
        let w = &mut srv.dims.here.weather;
        w.prev_rain = w.rain;
        w.rain = if raining { (w.rain as f64 + 0.01) as f32 } else { (w.rain as f64 - 0.01) as f32 };
        w.rain = w.rain.clamp(0.0, 1.0);
    }
    // le.c: int j = this.a(1.0F) calculateSkylightSubtracted (날씨 바로 뒤)
    let sub = match srv.world.dim {
        -1 => 11,
        1 => crate::mob::sky_subtracted_angle(0.0, rain_strength(srv), thunder_strength(srv)),
        _ => crate::mob::sky_subtracted(srv.level.day_time(), rain_strength(srv), thunder_strength(srv)),
    };
    srv.dims.here.weather.sky_sub = sub;
    // le.p() 나머지: 세기가 바뀌면 이 차원 사람에게 7/8
    let w = srv.dims.here.weather.clone();
    if w.prev_rain != w.rain {
        srv.broadcast(gm(7, w.rain));
    }
    if w.prev_thunder != w.thunder {
        srv.broadcast(gm(8, w.thunder));
    }
    if was != is_raining(srv) {
        send_all_dims(srv, &gm(if was { 2 } else { 1 }, 0.0));
        send_all_dims(srv, &gm(7, w.rain));
        send_all_dims(srv, &gm(8, w.thunder));
    }
}

/// lx.b(lf, le) updateTimeAndWeatherForPlayer 의 날씨 부분: 그 세계에 비가 오면 1 + 7 + 8
pub fn join_packets(srv: &mut Server) -> Vec<Out> {
    ensure(srv);
    if !is_raining(srv) {
        return vec![];
    }
    vec![gm(1, 0.0), gm(7, rain_strength(srv)), gm(8, thunder_strength(srv))]
}

/// /weather·/toggledownfall 이 쓰는 「비 켜기/끄기」 — 정품 ato.b(boolean) setRaining 만 (세기는 tick 이 따라간다)
pub fn set_raining(srv: &mut Server, on: bool) {
    set_bool(srv, "raining", on);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn srv() -> Server {
        // test_server 는 엔드(1) 세계 — 날씨는 하늘 있는 겉세계에서만 돈다
        let mut s = crate::server::test_server("weather", 0);
        s.world.dim = 0;
        s
    }

    #[test]
    fn strength_ramps_by_hundredths_and_flips_at_point_two() {
        let mut s = srv();
        s.level.data.set("raining", Tag::Byte(0));
        s.level.data.set("rainTime", Tag::Int(1000));
        s.level.data.set("thunderTime", Tag::Int(1000));
        tick(&mut s);
        assert_eq!(rain_strength(&s), 0.0);
        set_raining(&mut s, true);
        let mut flipped_at = None;
        for n in 1..=150 {
            tick(&mut s);
            if flipped_at.is_none() && is_raining(&s) {
                flipped_at = Some(n);
            }
        }
        // 0.01 씩 (f64 로 더하고 f32 로 자름) — 0.2 를 넘는 첫 틱은 같은 셈을 그대로 따라 구한다
        let mut v = 0.0f32;
        let mut want = None;
        for n in 1..=150 {
            v = ((v as f64 + 0.01) as f32).clamp(0.0, 1.0);
            if want.is_none() && v > 0.2 {
                want = Some(n);
            }
        }
        assert_eq!(flipped_at, want);
        // 정품 대조: 같은 셈을 JDK 17 로 돌린 값 (adm.p 의 (float)(r + 0.01)) — 20번째 틱에 0.2 를 넘는다
        assert_eq!(flipped_at, Some(20));
        assert_eq!(rain_strength(&s), 1.0);
        // 그치기: 1.0 에서 내려가 81번째 틱에 0.2 이하가 된다 (정품 같은 셈)
        set_raining(&mut s, false);
        s.level.data.set("rainTime", Tag::Int(100000));
        let mut down = None;
        for n in 1..=150 {
            tick(&mut s);
            if down.is_none() && !is_raining(&s) {
                down = Some(n);
            }
        }
        assert_eq!(down, Some(81));
    }

    #[test]
    fn clear_weather_time_pins_other_clocks() {
        let mut s = srv();
        s.level.data.set("clearWeatherTime", Tag::Int(5));
        s.level.data.set("raining", Tag::Byte(1));
        s.level.data.set("thundering", Tag::Byte(0));
        tick(&mut s);
        // adm.p: clear>0 → clear-1, thunderTime = thundering?1:2 → 그 뒤 thunderTime-- = 1, rainTime = 1 → 0 이 되며 비 그침
        assert_eq!(s.level.data.int("clearWeatherTime"), 4);
        assert_eq!(s.level.data.int("thunderTime"), 1);
        assert!(!s.level.data.boolean("raining"));
        assert_eq!(s.level.data.int("rainTime"), 0);
    }
}

#[cfg(test)]
mod nether_tests {
    use super::*;

    #[test]
    fn sky_less_dimension_keeps_strength_from_load() {
        // adm.C(): 세계를 열 때 비 오는 중이면 세기 1 — 네더·엔드는 adm.p 를 건너뛰어 그대로 남는다
        let mut s = crate::server::test_server("weather-end", 0);
        s.level.data.set("raining", Tag::Byte(1));
        s.level.data.set("rainTime", Tag::Int(1));
        for _ in 0..50 {
            tick(&mut s);
        }
        assert_eq!(rain_strength(&s), 1.0);
        assert_eq!(s.level.data.int("rainTime"), 1, "엔드에서는 시계도 안 돈다");
    }
}
