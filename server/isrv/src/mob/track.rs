//! 몹 추적 (정품 lh EntityTrackerEntry, la EntityTracker 의 IAnimals 등록 = 범위 80, 3 틱마다, 속도 보냄).
//!
//! 정품과 다른 점: 정품은 몹이 4 칸 넘게 움직였을 때와 플레이어가 움직였을 때만 보는 사람 목록을 다시 따지지만,
//! 여기서는 틱마다 모든 플레이어를 따진다 (보이고 안 보이는 결과는 같고, 조금 일찍 보일 수 있다).

use super::{Extra, Kind, Mob, ZombieKind};
use crate::proto::{Item, Out};
use crate::server::Server;
use std::collections::HashSet;

const RANGE: f64 = 80.0;
const FREQ: u32 = 3;

#[derive(Default, Clone, Debug)]
pub struct Tracker {
    pub watchers: HashSet<i32>,
    init: bool,
    /// lh.d/e/f encoded 위치 (1/32), g/h yaw/pitch, i 머리
    ex: i32,
    ey: i32,
    ez: i32,
    yaw: i32,
    pitch: i32,
    head: i32,
    /// lh.j/k/l 마지막 보낸 속도
    mx: f64,
    my: f64,
    mz: f64,
    /// lh.m updateCounter, v ticksSinceLastForcedTeleport, y lastOnGround
    counter: u32,
    since_tp: i32,
    last_ground: bool,
    /// 마지막 보낸 장비 (바뀌면 S04)
    equip: [Option<Item>; 5],
    /// pk.G velocityChanged (맞았을 때) → 모두에게 S12
    pub velocity_changed: bool,
    /// pk.ai isAirBorne (뛰거나 밀렸을 때) → 이번 틱 바로 갱신
    pub air_borne: bool,
    /// 마지막으로 알린 효과 (번호 → 세기, 입자) — 정품에 없는 추가 (아래 update 참고)
    effects: std::collections::BTreeMap<i32, (i32, bool)>,
    /// ---- raid1165 ---- 추적 갱신 횟수 (0 = 생긴 틱) — 1.16.5 속성 인스턴스가 생긴 때 (tables::attrs_created)
    ticks16: u32,
}

fn fl(v: f64) -> i32 {
    v.floor() as i32
}
fn fl32(v: f32) -> i32 {
    v.floor() as i32
}

fn vel(v: f64) -> i16 {
    (v.clamp(-3.9, 3.9) * 8000.0) as i16
}

impl Tracker {
    fn start(&mut self, m: &MobView) {
        self.init = true;
        self.ex = fl(m.x * 32.0);
        self.ey = fl(m.y * 32.0);
        self.ez = fl(m.z * 32.0);
        self.yaw = fl32(m.yaw * 256.0 / 360.0);
        self.pitch = fl32(m.pitch * 256.0 / 360.0);
        self.head = fl32(m.head * 256.0 / 360.0);
        self.last_ground = m.on_ground;
    }
}

/// 추적에 필요한 몹 값 (빌림 풀기용)
struct MobView {
    x: f64,
    y: f64,
    z: f64,
    yaw: f32,
    pitch: f32,
    head: f32,
    on_ground: bool,
}

/// S0F Spawn Mob (fl.<init>(pr))
pub fn spawn_packet(m: &Mob) -> Out {
    let mut o = Out::id(0x0F);
    o.varint(m.eid).u8(m.kind.net_id());
    o.i32(fl(m.b.pos.x * 32.0)).i32(fl(m.b.pos.y * 32.0)).i32(fl(m.b.pos.z * 32.0));
    o.i8((m.yaw * 256.0 / 360.0) as i32 as i8).i8((m.pitch * 256.0 / 360.0) as i32 as i8).i8((m.head_yaw * 256.0 / 360.0) as i32 as i8);
    o.i16(vel(m.b.vel.x)).i16(vel(m.b.vel.y)).i16(vel(m.b.vel.z));
    write_meta(&mut o, m);
    o
}

fn meta_packet(m: &Mob) -> Out {
    let mut o = Out::id(0x1C);
    o.varint(m.eid);
    // ---- mods v5 5단계 ---- 운반 엔티티(갑옷 거치대)에 있는 칸만
    if matches!(m.x, Extra::V5(_)) {
        crate::v5::ent::carrier_meta(&mut o, m);
        return o;
    }
    write_meta(&mut o, m);
    o
}

/// 정품 DataWatcher 칸 (pk.h, pr.h, ps.h, ph.h, 몹별 h())
pub fn write_meta(o: &mut Out, m: &Mob) {
    fn b(o: &mut Out, i: u8, v: i8) {
        o.u8(i).i8(v);
    }
    fn s(o: &mut Out, i: u8, v: i16) {
        o.u8((1 << 5) | i).i16(v);
    }
    fn int(o: &mut Out, i: u8, v: i32) {
        o.u8((2 << 5) | i).i32(v);
    }
    fn f(o: &mut Out, i: u8, v: f32) {
        o.u8((3 << 5) | i).f32(v);
    }
    fn st(o: &mut Out, i: u8, v: &str) {
        o.u8((4 << 5) | i).string(v);
    }
    // pk: 0 깃발 (1 불, 2 웅크림, 8 달리기, 16 먹기, 32 투명), 1 숨, 2 이름, 3 이름 늘 보임, 4 조용
    let mut flags = 0i8;
    if m.fire > 0 {
        flags |= 1;
    }
    let (color, ambient, invisible) = super::effects::metadata(m);
    if invisible {
        flags |= 32;
    }
    // ---- s1122 ---- 발광(1.12 vb.x): 1.8.9 에 없는 비트 0x04 를 빌려 v1122::meta 가 1.12 비트 0x40 으로 옮긴다
    if super::effects::has(m, 24) && crate::ver::current().v19() {
        flags |= 4;
    }
    // ---- fix12s-mob ---- 1.12 vp 손 쓰기 (활 당기기 ye): 1.8 꼴 0x10 → v1122::meta 가 손 상태(vp 6 비트 1)로
    if m.use_ticks.is_some() && crate::ver::current().v19() {
        flags |= 0x10;
    }
    // ---- ai165 ---- 1.16 드라운드 헤엄(bde.aJ setSwimming = 물 길찾기 쓰는 동안): 1.8.9 에 없는 0x80 을 빌림 → v1165::meta 가 1.16 0x10 으로
    if super::m16::swimming_flag(m) {
        flags |= 0x80u8 as i8;
    }
    b(o, 0, flags);
    s(o, 1, m.air as i16);
    st(o, 2, &m.custom_name);
    b(o, 3, 0);
    b(o, 4, 0);
    // pr: 6 체력, 7 물약 색, 8 물약 은은함, 9 꽂힌 화살
    f(o, 6, m.health);
    int(o, 7, color);
    b(o, 8, ambient as i8);
    b(o, 9, m.arrows as i8);
    // ps: 15 NoAI
    b(o, 15, m.no_ai as i8);
    // ---- rest165 ---- 1.16 월드: aqn.s setAggressive (좀비 갈래·드라운드 팔 들기 — axm ZombieAttackGoal). 1.8 에 없는 30 을 빌림
    // (v1122::meta 54|57 → 1.12 14 · 200.. 은 그대로 30 → v1165::meta 가 깃발 14 의 0x04 로)
    if crate::flat::on() && matches!(m.kind, Kind::Zombie | Kind::PigZombie | Kind::M16(super::m16::N16::Drowned)) {
        b(o, 30, m.aggressive as i8);
    }
    match &m.x {
        Extra::Zombie { child, kind, profession } => {
            b(o, 12, *child as i8);
            // 13: 0 좀비 · 1 주민 · 2 허스크 (와이어 v1122::meta::mob_kind_1122 가 1.12 종류 23 으로 — 1.8.9 클라엔 2 를 보통 좀비로 봄)
            b(o, 13, kind.id());
            b(o, 14, m.convert.is_some() as i8);
            // 16: 1.12 좀비 주민 직업 (와이어가 adu 16 VarInt 로). 1.8.9 서버는 안 보낸다
            if *kind == ZombieKind::Villager && crate::v1122::item::on() {
                b(o, 16, *profession as i8);
            }
        }
        // 13: 0 보통 · 1 위더 · 2 스트레이 (와이어가 1.12 종류 6 으로)
        Extra::Skeleton { kind, .. } => b(o, 13, kind.id()),
        Extra::Creeper { state, ignited, powered, .. } => {
            b(o, 16, *state);
            b(o, 17, *powered as i8);
            b(o, 18, *ignited as i8);
        }
        Extra::Spider => b(o, 16, if m.b.collided_h { 1 } else { 0 }),
        Extra::Slime { size, .. } => b(o, 16, *size as i8),
        Extra::Enderman { carried, screaming, .. } => {
            // vo.a(alz): DW16 = afh.f(상태) = id + (meta << 12), DW17 은 1.8 에서 안 씀 (0)
            s(o, 16, ((*carried >> 4) | ((*carried & 15) << 12)) as i16);
            b(o, 17, 0);
            b(o, 18, *screaming as i8);
        }
        Extra::Animal(_) if m.kind.only_1122() => super::m12::write_meta(o, m),
        // ---- mob1165 ---- 1.16 동물은 나이도 1.16 번호(+8)로 (m16::write_meta)
        Extra::Animal(_) if matches!(m.kind, Kind::M16(_)) => super::m16::write_meta(o, m),
        Extra::Animal(a) => {
            // ph: 12 나이 (아기 -1, 어른 0/1 — ph.h: b(12, (byte) clamp(age, -1, 1)))
            b(o, 12, a.age.clamp(-1, 1) as i8);
            match m.kind {
                Kind::Pig => b(o, 16, a.saddle as i8),
                Kind::Sheep => b(o, 16, (a.color & 15) as i8 | if a.sheared { 16 } else { 0 }),
                Kind::Wolf => {
                    // tu: 16 깃발 (1 앉음, 2 화남, 4 길듦), 17 주인 / ua: 18 체력, 19 구걸, 20 목걸이 색 (빨강 = 14)
                    b(o, 16, (a.sitting as i8) | if a.angry { 2 } else { 0 } | if a.tamed { 4 } else { 0 });
                    st(o, 17, &a.owner.map(super::more::uuid_str).unwrap_or_default());
                    f(o, 18, m.health);
                    b(o, 19, a.begging as i8);
                    b(o, 20, (a.color & 15) as i8);
                }
                _ => {}
            }
        }
        Extra::None => {}
        Extra::More(_) => super::more::write_meta(o, m),
        Extra::Nether(_) => super::nether::write_meta(o, m),
        Extra::Guardian(_) => super::guardian::write_meta(o, m),
        Extra::Wither(_) => super::wither::write_meta(o, m),
        Extra::M12(_) => super::m12::write_meta(o, m),
        Extra::M16(_) => super::m16::write_meta(o, m),
        // ---- mods v5 5단계 ---- meta_packet 이 carrier_meta 로 먼저 돌린다 (여기 안 옴)
        Extra::V5(_) => {}
    }
    // 마녀 21 · 말 16/19/20/22 · 오셀롯 16/17/18 · 토끼 18
    super::more2::write_meta(o, m);
    o.u8(0x7F);
}

/// S20 Entity Properties: 지켜보는 속성 (최대 체력·이동 속도)
fn props_packet(m: &Mob) -> Out {
    let mut o = Out::id(0x20);
    o.varint(m.eid).i32(2);
    o.string("generic.maxHealth").f64(m.attrs.max_health).varint(0);
    o.string("generic.movementSpeed").f64(m.attrs.speed).varint(0);
    o
}

/// ---- raid1165 ---- 1.16.5 서버: 속성 목록 → S20 (빈 목록이면 None — 정품은 안 보냄)
fn props_list(m: &Mob, v: &[(&str, f64)]) -> Option<Out> {
    if v.is_empty() {
        return None;
    }
    let mut o = Out::id(0x20);
    o.varint(m.eid).i32(v.len() as i32);
    for (k, x) in v {
        o.string(k).f64(*x).varint(0);
    }
    Some(o)
}

/// 1.16.5 짝짓기 때 속성: 생긴 틱이면 그때 있는 것만, 지난 몹이면 + 이동 속도 (첫 baseTick 이 만듦)
fn props16_pair(m: &Mob, aged: bool) -> Option<Out> {
    let mut v = crate::v1165::tables::attrs_created(m.kind.net_id() as i32, m.attrs.max_health, m.attrs.speed);
    if aged && !v.iter().any(|a| a.0 == "generic.movementSpeed") {
        v.push(("generic.movementSpeed", m.attrs.speed));
    }
    props_list(m, &v)
}

fn equip_packet(eid: i32, slot: i16, it: Option<&Item>) -> Out {
    let mut o = Out::id(0x04);
    o.varint(eid).i16(slot).slot(it);
    o
}

/// 서버 틱마다: 보는 사람 갱신, 움직임 보내기, 죽은 몹 지우기
pub fn tick(srv: &mut Server) {
    let mut gone: Vec<(i32, Vec<i32>)> = Vec::new();
    let mut list = std::mem::take(&mut srv.mobs.list);
    for m in list.iter_mut() {
        if m.removed {
            gone.push((m.eid, m.track.watchers.iter().copied().collect()));
            // ---- ai165 ---- 물고기 무리 표(m16::school)에서도 지움
            super::m16::school::forget(m.eid);
            continue;
        }
        update(srv, m);
    }
    list.retain(|m| !m.removed);
    // 지우는 동안 새로 들어온 몹 (없어야 하지만) 보존
    list.append(&mut srv.mobs.list);
    srv.mobs.list = list;
    // S13 은 플레이어마다 한 번에 (정품 lf.d(pk) → 다음 틱 onUpdate 에서 모아 보냄)
    let mut per: std::collections::HashMap<i32, Vec<i32>> = Default::default();
    for (eid, ws) in gone {
        for w in ws {
            per.entry(w).or_default().push(eid);
        }
    }
    for p in &srv.players {
        if let Some(ids) = per.get(&p.eid) {
            let mut o = Out::id(0x13);
            o.varint(ids.len() as i32);
            for &e in ids {
                o.varint(e);
            }
            p.conn.send(o);
        }
    }
}

fn visible(m: &Mob, t: &Tracker, p: &crate::player::Player) -> bool {
    if !p.joined {
        return false;
    }
    let dx = p.x - t.ex as f64 / 32.0;
    let dz = p.z - t.ez as f64 / 32.0;
    let chunk = ((m.b.pos.x.floor() as i32) >> 4, (m.b.pos.z.floor() as i32) >> 4);
    (-RANGE..=RANGE).contains(&dx) && (-RANGE..=RANGE).contains(&dz) && p.sent.contains(&chunk)
}

fn update(srv: &Server, m: &mut Mob) {
    let view = MobView { x: m.b.pos.x, y: m.b.pos.y, z: m.b.pos.z, yaw: m.yaw, pitch: m.pitch, head: m.head_yaw, on_ground: m.b.on_ground };
    let mut t = std::mem::take(&mut m.track);
    if !t.init {
        t.start(&view);
        t.mx = m.b.vel.x;
        t.my = m.b.vel.y;
        t.mz = m.b.vel.z;
    }
    // lh.b(lf) updatePlayerEntity
    let mut removed = Vec::new();
    for p in &srv.players {
        let vis = visible(m, &t, p);
        if vis && !t.watchers.contains(&p.eid) {
            t.watchers.insert(p.eid);
            // ---- mods v5 5단계 ---- 모드 몹: gesshoku:ent(우리 클라만) → 운반 엔티티 S0E (메타는 아래 S1C)
            if let Extra::V5(v) = &m.x {
                if p.v5.st == crate::v5::srv::St::Ready {
                    p.conn.send(crate::v5::ent::ent_packet(m.eid, v.num, &v.def.name));
                }
                p.conn.send(crate::v5::ent::carrier_spawn(m));
                crate::v7::on_track_start(m, p); // ---- mods v7 몸 ---- 좌석
            } else {
                p.conn.send(spawn_packet(m));
            }
            // 정품 lh.b(lf): 탄 엔티티를 추적하기 시작하면 S1B(Attach) 도 보낸다
            if let Some(v) = m.riding {
                let mut a = Out::id(0x1B);
                a.i32(m.eid).i32(v).u8(0);
                p.conn.send(a);
            }
            // lh.b(lf): ps.cd() != null 이면 hl(1) 끈
            if let Some(a) = crate::lead::spawn_extra(m) {
                p.conn.send(a);
            }
            p.conn.send(meta_packet(m));
            if crate::flat::on() && !matches!(m.x, Extra::V5(_)) {
                if let Some(o) = props16_pair(m, t.ticks16 > 0) {
                    p.conn.send(o);
                }
            } else {
                p.conn.send(props_packet(m));
            }
            let mut o = Out::id(0x12);
            o.varint(m.eid).i16(vel(m.b.vel.x)).i16(vel(m.b.vel.y)).i16(vel(m.b.vel.z));
            p.conn.send(o);
            for (k, it) in m.equipment.iter().enumerate() {
                if let Some(it) = it {
                    p.conn.send(equip_packet(m.eid, k as i16, Some(it)));
                }
            }
            // lh.b(lf) 끝: pr.bl() 걸린 효과마다 S1D (ib(int, pf)) — 추적을 시작할 때만 (그 뒤 새 효과는 안 보낸다)
            for e in m.effects.values() {
                let mut o = Out::id(0x1D);
                o.varint(m.eid).i8(e.id as i8).i8(e.amp as i8).varint(e.dur.min(32767)).bool(!e.particles);
                p.conn.send(o);
            }
        } else if !vis && t.watchers.contains(&p.eid) {
            t.watchers.remove(&p.eid);
            removed.push(p.eid);
        }
    }
    // 정품과 다름 (shino 지시): 정품 1.8.9 는 몹 효과를 추적 시작 때만 보내 이미 보이는 몹에 새로 건 효과
    // (예: 나약함 물약)를 클라가 모른다 → 클라 we.a(wn) 가 치료 대신 먹기로 넘어간다. 바뀔 때마다 S1D/S1E 를 보낸다.
    let now: std::collections::BTreeMap<i32, (i32, bool)> = m.effects.values().map(|e| (e.id, (e.amp, e.particles))).collect();
    if now != t.effects {
        for p in &srv.players {
            if !t.watchers.contains(&p.eid) {
                continue;
            }
            for (id, &(amp, particles)) in &now {
                if t.effects.get(id) != Some(&(amp, particles)) {
                    let dur = m.effects.get(id).map_or(0, |e| e.dur);
                    let mut o = Out::id(0x1D);
                    o.varint(m.eid).i8(*id as i8).i8(amp as i8).varint(dur.min(32767)).bool(!particles);
                    p.conn.send(o);
                }
            }
            for id in t.effects.keys().filter(|id| !now.contains_key(id)) {
                let mut o = Out::id(0x1E);
                o.varint(m.eid).i8(*id as i8);
                p.conn.send(o);
            }
        }
        t.effects = now;
    }
    // 나간 플레이어 정리
    t.watchers.retain(|w| srv.players.iter().any(|p| p.eid == *w));
    for p in &srv.players {
        if removed.contains(&p.eid) {
            let mut o = Out::id(0x13);
            o.varint(1).varint(m.eid);
            p.conn.send(o);
        }
    }
    let send = |t: &Tracker, o: &Out| {
        for p in &srv.players {
            if t.watchers.contains(&p.eid) {
                p.conn.send_raw(o.0.clone());
            }
        }
    };
    // 장비 바뀜 (pr.t_ 의 장비 비교 → S04)
    for k in 0..5 {
        if t.equip[k] != m.equipment[k] {
            t.equip[k] = m.equipment[k].clone();
            send(&t, &equip_packet(m.eid, k as i16, m.equipment[k].as_ref()));
        }
    }
    if t.counter % FREQ == 0 || t.air_borne || m.meta_dirty || crate::v7::every_tick(m) {
        t.since_tp += 1;
        let k = fl(view.x * 32.0);
        let j1 = fl(view.y * 32.0);
        let k1 = fl(view.z * 32.0);
        let l1 = fl32(view.yaw * 256.0 / 360.0);
        let i2 = fl32(view.pitch * 256.0 / 360.0);
        let (j2, k2, i) = (k - t.ex, j1 - t.ey, k1 - t.ez);
        let moved = j2.abs() >= 4 || k2.abs() >= 4 || i.abs() >= 4 || t.counter % 60 == 0;
        let turned = (l1 - t.yaw).abs() >= 4 || (i2 - t.pitch).abs() >= 4;
        let mut pkt = None;
        if t.counter > 0 {
            let small = |v: i32| (-128..128).contains(&v);
            if small(j2) && small(k2) && small(i) && t.since_tp <= 400 && t.last_ground == view.on_ground {
                if moved && turned {
                    let mut o = Out::id(0x17);
                    o.varint(m.eid).i8(j2 as i8).i8(k2 as i8).i8(i as i8).i8(l1 as i8).i8(i2 as i8).bool(view.on_ground);
                    pkt = Some(o);
                } else if moved {
                    let mut o = Out::id(0x15);
                    o.varint(m.eid).i8(j2 as i8).i8(k2 as i8).i8(i as i8).bool(view.on_ground);
                    pkt = Some(o);
                } else if turned {
                    let mut o = Out::id(0x16);
                    o.varint(m.eid).i8(l1 as i8).i8(i2 as i8).bool(view.on_ground);
                    pkt = Some(o);
                }
            } else {
                t.last_ground = view.on_ground;
                t.since_tp = 0;
                let mut o = Out::id(0x18);
                o.varint(m.eid).i32(k).i32(j1).i32(k1).i8(l1 as i8).i8(i2 as i8).bool(view.on_ground);
                pkt = Some(o);
            }
        }
        // 속도 (u = sendVelocityUpdates)
        let (dx, dy, dz) = (m.b.vel.x - t.mx, m.b.vel.y - t.my, m.b.vel.z - t.mz);
        let d4 = dx * dx + dy * dy + dz * dz;
        if d4 > 0.02 * 0.02 || d4 > 0.0 && m.b.vel.x == 0.0 && m.b.vel.y == 0.0 && m.b.vel.z == 0.0 {
            t.mx = m.b.vel.x;
            t.my = m.b.vel.y;
            t.mz = m.b.vel.z;
            let mut o = Out::id(0x12);
            o.varint(m.eid).i16(vel(t.mx)).i16(vel(t.my)).i16(vel(t.mz));
            send(&t, &o);
        }
        if let Some(o) = pkt {
            send(&t, &o);
        }
        if m.meta_dirty {
            m.meta_dirty = false;
            send(&t, &meta_packet(m));
        }
        if moved {
            t.ex = k;
            t.ey = j1;
            t.ez = k1;
        }
        if turned {
            t.yaw = l1;
            t.pitch = i2;
        }
        let h = fl32(view.head * 256.0 / 360.0);
        if (h - t.head).abs() >= 4 {
            let mut o = Out::id(0x19);
            o.varint(m.eid).i8(h as i8);
            send(&t, &o);
            t.head = h;
        }
        t.air_borne = false;
    }
    t.counter += 1;
    if t.velocity_changed {
        let mut o = Out::id(0x12);
        o.varint(m.eid).i16(vel(m.b.vel.x)).i16(vel(m.b.vel.y)).i16(vel(m.b.vel.z));
        send(&t, &o);
        t.velocity_changed = false;
    }
    // ---- raid1165 ---- 1.16.5: 첫 틱 sendChanges — 생길 때 만든 인스턴스(dirty) 한 번 더 · 없던 이동 속도는 그것만 (attrs.sh 실측 차례)
    if crate::flat::on() && t.ticks16 == 1 && !matches!(m.x, Extra::V5(_)) {
        let v = crate::v1165::tables::attrs_created(m.kind.net_id() as i32, m.attrs.max_health, m.attrs.speed);
        let mut outs: Vec<Out> = props_list(m, &v).into_iter().collect();
        if !v.iter().any(|a| a.0 == "generic.movementSpeed") {
            outs.extend(props_list(m, &[("generic.movementSpeed", m.attrs.speed)]));
        }
        for p in srv.players.iter().filter(|p| t.watchers.contains(&p.eid)) {
            for o in &outs {
                p.conn.send(Out(o.0.clone()));
            }
        }
    }
    t.ticks16 = t.ticks16.saturating_add(1);
    m.track = t;
}
