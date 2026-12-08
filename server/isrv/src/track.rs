//! ---- c1102 ---- 정품 `lh` EntityTrackerEntry 의 위치·속도·메타 보내기 (lh.java:59-196) 를 탈것(수레·보트)이 함께 쓴다.
//! `la.a(pk)` 설정: 수레 `va`·보트 `ux` 모두 범위 80, 주기 c = 3, 속도 보냄 u = true. (범위로 보는 사람 고르기는 아직 없다 — 모두에게)
//!
//! 한 틱의 순서 (탈것 아닌 갈래, `this.a.m == null`):
//! `m % c == 0 || ai(isAirBorne) || 데이터 감시 바뀜` 이면 v++ → 위치/회전 차로 S15/S16/S17 또는 S18 (±128 밖·v>400·onGround 바뀜) →
//! 속도 차² > 0.02² 면 S12 → 위치 패킷 → `b()` 바뀐 메타 S1C → 보낸 값 갱신 → ai = false. 그 뒤 m++, velocityChanged(G) 면 S12.

use crate::proto::Out;
use crate::server::Server;

/// d/e/f = 보낸 1/32 자리, g/h = 보낸 yaw/pitch (1/256 바퀴), j/k/l = 보낸 속도, m = updateCounter,
/// v = 마지막 강제 텔레포트 뒤 갱신 수, y = 마지막 onGround
#[derive(Default, Clone, Debug)]
pub struct Track {
    init: bool,
    d: i32,
    e: i32,
    f: i32,
    g: i32,
    h: i32,
    j: f64,
    k: f64,
    l: f64,
    m: u32,
    v: i32,
    y: bool,
    /// lh.c 갱신 주기 (0 = 3 — 수레·보트·갑옷 거치대가 쓰던 값). ---- item-motion ---- 아이템 uz 는 la.a 의 20
    c: u32,
}

/// 이번 틱 엔티티 상태
pub struct Snap {
    pub eid: i32,
    pub pos: (f64, f64, f64),
    pub yaw: f32,
    pub pitch: f32,
    pub vel: (f64, f64, f64),
    pub on_ground: bool,
}

/// hm(S12) 의 1/8000 단위 (±3.9 로 자름)
pub fn vel8000(v: f64) -> i16 {
    (v.clamp(-3.9, 3.9) * 8000.0) as i16
}

/// ns.d(float) floor
fn fl32(v: f32) -> i32 {
    v.floor() as i32
}

impl Track {
    /// 보낸 횟수 m (시험용)
    pub fn counter(&self) -> u32 {
        self.m
    }

    /// ---- item-motion ---- new lh(pk, 범위, c, u) + lh.b(lf) 보는 사람 붙이기: d/e/f·g/h·y 는 생성 때 자리, j/k/l 은 그때 motion
    pub fn start(c: u32, s: &Snap) -> Track {
        let (x, y, z) = ((s.pos.0 * 32.0).floor() as i32, (s.pos.1 * 32.0).floor() as i32, (s.pos.2 * 32.0).floor() as i32);
        Track { init: true, d: x, e: y, f: z, g: fl32(s.yaw * 256.0 / 360.0), h: fl32(s.pitch * 256.0 / 360.0), j: s.vel.0, k: s.vel.1, l: s.vel.2, m: 0, v: 0, y: s.on_ground, c }
    }

    /// lh.a(List) 한 번. `airborne` = pk.ai, `meta` = 바뀐 데이터 감시(lh.b() 의 hk S1C, 없으면 None),
    /// `vel_changed` = pk.G (때려서 ac() 가 세움 → 틱 끝에 S12). 돌려주는 값: 이번 틱에 추적을 돌렸는지 (ai 를 내릴지)
    pub fn tick(&mut self, srv: &Server, s: &Snap, airborne: bool, meta: Option<Out>, vel_changed: bool) -> bool {
        let (x, y, z) = ((s.pos.0 * 32.0).floor() as i32, (s.pos.1 * 32.0).floor() as i32, (s.pos.2 * 32.0).floor() as i32);
        let yaw = fl32(s.yaw * 256.0 / 360.0);
        let pitch = fl32(s.pitch * 256.0 / 360.0);
        if !self.init {
            // lh.<init>: d/e/f = floor(pos·32), g/h = 각도, j/k/l = motion, y = onGround (생성 패킷이 같은 값으로 갔다)
            *self = Track { init: true, d: x, e: y, f: z, g: yaw, h: pitch, j: s.vel.0, k: s.vel.1, l: s.vel.2, m: 0, v: 0, y: s.on_ground, c: self.c };
        }
        let c = if self.c == 0 { 3 } else { self.c };
        let ran = self.m % c == 0 || airborne || meta.is_some();
        if ran {
            self.v += 1;
            let (dx, dy, dz) = (x - self.d, y - self.e, z - self.f);
            let moved = dx.abs() >= 4 || dy.abs() >= 4 || dz.abs() >= 4 || self.m % 60 == 0;
            let rot = (yaw - self.g).abs() >= 4 || (pitch - self.h).abs() >= 4;
            let mut pkt: Option<Out> = None;
            if self.m > 0 {
                if (-128..128).contains(&dx) && (-128..128).contains(&dy) && (-128..128).contains(&dz) && self.v <= 400 && self.y == s.on_ground {
                    if !(moved && rot) {
                        if moved {
                            let mut o = Out::id(0x15);
                            o.varint(s.eid).i8(dx as i8).i8(dy as i8).i8(dz as i8).bool(s.on_ground);
                            pkt = Some(o);
                        } else if rot {
                            let mut o = Out::id(0x16);
                            o.varint(s.eid).i8(yaw as i8).i8(pitch as i8).bool(s.on_ground);
                            pkt = Some(o);
                        }
                    } else {
                        let mut o = Out::id(0x17);
                        o.varint(s.eid).i8(dx as i8).i8(dy as i8).i8(dz as i8).i8(yaw as i8).i8(pitch as i8).bool(s.on_ground);
                        pkt = Some(o);
                    }
                } else {
                    self.y = s.on_ground;
                    self.v = 0;
                    let mut o = Out::id(0x18);
                    o.varint(s.eid).i32(x).i32(y).i32(z).i8(yaw as i8).i8(pitch as i8).bool(s.on_ground);
                    pkt = Some(o);
                }
            }
            // u = true: 속도 차² > 0.02² 이거나, 차가 있고 지금 속도가 0 이면 S12
            let (ex, ey, ez) = (s.vel.0 - self.j, s.vel.1 - self.k, s.vel.2 - self.l);
            let d2 = ex * ex + ey * ey + ez * ez;
            if d2 > 0.02 * 0.02 || d2 > 0.0 && s.vel.0 == 0.0 && s.vel.1 == 0.0 && s.vel.2 == 0.0 {
                self.j = s.vel.0;
                self.k = s.vel.1;
                self.l = s.vel.2;
                let mut v = Out::id(0x12);
                v.varint(s.eid).i16(vel8000(self.j)).i16(vel8000(self.k)).i16(vel8000(self.l));
                srv.broadcast(v);
            }
            if let Some(o) = pkt {
                srv.broadcast(o);
            }
            // lh.b(): 데이터 감시가 바뀌었으면 hk(S1C)
            if let Some(m) = meta {
                srv.broadcast(m);
            }
            if moved {
                self.d = x;
                self.e = y;
                self.f = z;
            }
            if rot {
                self.g = yaw;
                self.h = pitch;
            }
        }
        self.m += 1;
        // pk.G velocityChanged → hm(S12) (lh.java:186-189)
        if vel_changed {
            let mut v = Out::id(0x12);
            v.varint(s.eid).i16(vel8000(s.vel.0)).i16(vel8000(s.vel.1)).i16(vel8000(s.vel.2));
            srv.broadcast(v);
        }
        ran
    }
}
