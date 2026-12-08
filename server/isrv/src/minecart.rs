//! 광산 수레 (정품 `va` EntityMinecart + `vb` 상자 · `ve` 화로 · `vi` TNT · `vf` 호퍼 · `vc` 명령 블록 · `vg` 빈 수레).
//!
//! 레일 이동은 `va.a(cj, alz)` moveAlongTrack 과 `va.k(double,double,double)` getPos 를 그대로 옮겼다.
//! 레일 모양 표는 `va.c` (0 north_south … 9 north_east), 모양 계산은 `afe.a` (BlockRailBase).
//! 동력 레일은 `va.a` 안의 0.06 가속, 감지 레일은 `agc.e`, 작동 레일은 `va.a(int,int,int,boolean)` 파생들.
//!
//! 정품과 다른 점: 레일 위 수레끼리 밀기는 방향·속도 나눔만 옮기고 모서리 처리는 간단판,
//! 수레가 플레이어를 미는 것은 위치가 클라 권위라 몹만 민다. 명령 블록 수레는 설치·저장만 하고 명령은 실행하지 않는다.

use crate::block;
use crate::nbt::{Compound, Tag};
use crate::proto::{Item, Out};
use crate::server::{angle, Server};
use crate::tick;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CartKind {
    Rideable,
    Chest,
    Furnace,
    Tnt,
    Spawner,
    Hopper,
    Command,
}

impl CartKind {
    fn ordinal(self) -> i32 {
        match self {
            CartKind::Rideable => 0,
            CartKind::Chest => 1,
            CartKind::Furnace => 2,
            CartKind::Tnt => 3,
            CartKind::Spawner => 4,
            CartKind::Hopper => 5,
            CartKind::Command => 6,
        }
    }
    fn from_ordinal(n: i32) -> CartKind {
        match n {
            1 => CartKind::Chest,
            2 => CartKind::Furnace,
            3 => CartKind::Tnt,
            4 => CartKind::Spawner,
            5 => CartKind::Hopper,
            6 => CartKind::Command,
            _ => CartKind::Rideable,
        }
    }
    fn save_id(self) -> &'static str {
        match self {
            CartKind::Rideable => "MinecartRideable",
            CartKind::Chest => "MinecartChest",
            CartKind::Furnace => "MinecartFurnace",
            CartKind::Tnt => "MinecartTNT",
            CartKind::Spawner => "MinecartSpawner",
            CartKind::Hopper => "MinecartHopper",
            CartKind::Command => "MinecartCommandBlock",
        }
    }
    fn slots(self) -> usize {
        match self {
            CartKind::Chest => 27,
            CartKind::Hopper => 5,
            _ => 0,
        }
    }
}

pub struct Cart {
    pub eid: i32,
    pub kind: CartKind,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub vx: f64,
    pub vy: f64,
    pub vz: f64,
    pub yaw: f32,
    pub prev_yaw: f32,
    pub on_ground: bool,
    pub flipped: bool,
    pub removed: bool,
    /// 탄 플레이어 eid (va.l riddenByEntity)
    pub rider: Option<i32>,
    /// va.p() Damage (부수기 누적)
    pub damage: f32,
    /// va.q() RollingAmplitude
    pub rolling_amp: i32,
    /// va.r() RollingDirection
    pub rolling_dir: i32,
    pub items: Vec<Option<Item>>,
    /// ve: 연료 틱
    pub fuel: i32,
    pub push_x: f64,
    pub push_z: f64,
    /// vi: TNT 점화 (-1 = 안 점화)
    pub fuse: i32,
    /// vf: 작동 레일로 잠금 (a)
    pub disabled: bool,
    pub cooldown: i32,
    /// pk.W ticksExisted
    pub age: i32,
    /// vc.b: 명령 블록 수레가 마지막으로 실행한 틱 (4틱에 한 번)
    pub cmd_last: i32,
    pub last_pos: (i32, i32, i32),
    pub custom_name: String,
    pub nbt_extra: Compound,
    /// ---- c1102 ---- 정품 lh(EntityTrackerEntry) 의 수레 추적 상태 — la.a(pk): 수레는 범위 80·3틱마다·속도 보냄(true)
    trk: crate::track::Track,
    /// ---- c1102 ---- 클라에 마지막으로 간 데이터 감시 17 RollingAmplitude·18 RollingDirection·19 Damage (pz 의 바뀜 표시 대신)
    meta_sent: (i32, i32, f32),
    /// ---- c1102 ---- pk.G velocityChanged — 때리면 ac() 가 세운다 (va.java:110) → 추적기가 틱 끝에 S12
    pub vel_changed: bool,
    /// ---- c1102 ---- pk.ai isAirBorne — 탄 사람의 이동 패킷이 오면 lm.a(ip)(lm.java:154) 가 세운다.
    /// 세워져 있으면 추적기가 3틱을 기다리지 않고 이번 틱에 보낸다 (lh.java:94), 보낸 뒤 내린다 (lh.java:188)
    pub airborne: bool,
    sent_fuel: bool,
    /// ---- c1102 ---- 이 틱 moveEntity 가 볼 엔티티 충돌 상자 (adm.a(pk,aug) 의 엔티티 부분: 남의 S() + va.j(e) = 밀리는 엔티티의 상자).
    /// 틱 앞에 tick() 이 채운다 — 저장 안 함
    ent_boxes: Vec<crate::mob::phys::Aabb>,
    /// ---- c1102 ---- 이 수레를 탄 몹 eid (몹 쪽 mob.riding) — 틱 앞에 채운다. 정품 va.l 은 플레이어·몹 구분이 없다
    mob_rider: Option<i32>,
    /// ---- onecmd ---- pk.m ridingEntity (ride.rs). 탄 동안 tick() 은 건너뛰고 ride::tick 이 pk.ak 로 돌린다
    pub riding: Option<i32>,
    /// ---- onecmd ---- vc.a(int,int,int,boolean) 가 이번 t_() 에서 명령을 돌려야 함 — 수레 목록을 되돌린 뒤 run_pending 이 돌린다
    /// (정품은 t_() 한가운데서 돈다. 목록을 빼 둔 채 돌리면 @e·kill 이 수레를 못 본다)
    /// 켜진 순간의 자리 (pk.s/t/u — 탄 수레는 t_() 뒤 탈것 자리로 돌아가므로 그때 자리를 들고 간다)
    cmd_pending: Option<(f64, f64, f64)>,
}

impl Cart {
    /// ---- onecmd ---- 이번 t_() 에서 명령을 돌려야 하나 (ride.rs)
    pub(crate) fn cmd_pending_now(&self) -> bool {
        self.cmd_pending.is_some()
    }
    fn new(eid: i32, kind: CartKind, x: f64, y: f64, z: f64) -> Cart {
        Cart {
            eid,
            kind,
            x,
            y,
            z,
            vx: 0.0,
            vy: 0.0,
            vz: 0.0,
            yaw: 0.0,
            prev_yaw: 0.0,
            on_ground: false,
            flipped: false,
            removed: false,
            rider: None,
            damage: 0.0,
            rolling_amp: 0,
            rolling_dir: 1,
            items: vec![None; kind.slots()],
            fuel: 0,
            push_x: 0.0,
            push_z: 0.0,
            fuse: -1,
            disabled: false,
            cooldown: 0,
            last_pos: (0, 0, 0),
            custom_name: String::new(),
            nbt_extra: Compound::new(),
            age: 0,
            cmd_last: 0,
            trk: crate::track::Track::default(),
            meta_sent: (0, 1, 0.0),
            vel_changed: false,
            airborne: false,
            sent_fuel: false,
            riding: None,
            cmd_pending: None,
            ent_boxes: Vec::new(),
            mob_rider: None,
        }
    }

    /// pm 등록 이름 (선택자 type=)
    pub fn type_name(&self) -> &'static str {
        self.kind.save_id()
    }

    /// va.l != null (탄 엔티티가 있나) — 플레이어든 몹이든
    fn ridden(&self) -> bool {
        self.rider.is_some() || self.mob_rider.is_some()
    }

    /// 수레 상자 (va: setSize(0.98F, 0.7F))
    pub(crate) fn bb(&self) -> crate::mob::phys::Aabb {
        let hw = self.half_width();
        crate::mob::phys::Aabb::new(self.x - hw, self.y, self.z - hw, self.x + hw, self.y + self.height(), self.z + hw)
    }

    fn max_speed(&self) -> f64 {
        // va.m() 0.4, ve.m() 0.2
        if self.kind == CartKind::Furnace {
            0.2
        } else {
            0.4
        }
    }

    fn half_width(&self) -> f64 {
        0.49
    }
    fn height(&self) -> f64 {
        0.7
    }
}

fn alloc_eid() -> i32 {
    crate::vehicle::with(|s| {
        if s.next_cart < 200_000_000 {
            s.next_cart = 200_000_000;
        }
        s.next_cart += 1;
        s.next_cart
    })
}

fn spawn_packets(c: &Cart) -> Vec<Out> {
    let mut v = Vec::new();
    let mut o = Out::id(0x0E);
    // S0E: 종류 10 (광산 수레), 데이터 = va.a ordinal (0 이면 속도 칸 없음 — 정품과 같다)
    o.varint(c.eid).u8(10).i32((c.x * 32.0).floor() as i32).i32((c.y * 32.0).floor() as i32).i32((c.z * 32.0).floor() as i32);
    o.i8(0).i8(angle(c.yaw)).i32(c.kind.ordinal());
    if c.kind.ordinal() != 0 {
        o.i16(vel(c.vx)).i16(vel(c.vy)).i16(vel(c.vz));
    }
    v.push(o);
    if !c.custom_name.is_empty() {
        let mut m = Out::id(0x1C);
        m.varint(c.eid).u8((4 << 5) | 2).string(&c.custom_name).u8(0x7F);
        v.push(m);
    }
    if c.kind == CartKind::Furnace {
        let mut m = Out::id(0x1C);
        m.varint(c.eid).u8((0 << 5) | 16).i8(if c.fuel > 0 { 1 } else { 0 }).u8(0x7F);
        v.push(m);
    }
    if c.kind == CartKind::Command {
        v.push(command_meta(c));
    }
    v
}

/// vc 데이터 감시 23 명령·24 마지막 출력(채팅 JSON) — adc.h()
fn command_meta(c: &Cart) -> Out {
    let mut m = Out::id(0x1C);
    m.varint(c.eid).u8((4 << 5) | 23).string(c.nbt_extra.str("Command")).u8((4 << 5) | 24).string(c.nbt_extra.str("LastOutput")).u8(0x7F);
    m
}

/// adc.m TrackOutput (없으면 참)
fn track_output(t: &Compound) -> bool {
    !t.has("TrackOutput") || t.boolean("TrackOutput")
}

/// adc.a(adm) — 수레 자리(vc.d = 위치)에서 명령 실행, 결과 수는 SuccessCount
/// vc.a(int,int,int,boolean) 의 adc.a(adm) — 수레 목록이 stash 에 돌아와 있을 때 부른다 (cmd_pending).
/// 보낸 사람 자리: 블록 기준 vc.c() = cj(x, y + 0.5, z), 엔티티 기준 vc.d() = (x, y, z)
pub(crate) fn run_pending(srv: &mut Server, eid: i32) {
    let got = crate::vehicle::with(|s| {
        let c = s.carts.iter_mut().find(|c| c.eid == eid && c.cmd_pending.is_some())?;
        let at = c.cmd_pending.take()?;
        c.nbt_extra.remove("LastOutput");
        let label = Some(c.nbt_extra.str("CustomName")).filter(|n| !n.is_empty()).unwrap_or("@").to_string();
        Some((c.nbt_extra.str("Command").to_string(), at, track_output(&c.nbt_extra), label))
    });
    let Some((cmd, pos, track, label)) = got else { return };
    let mut success = 0;
    let mut out = None;
    // adc.a(adm): enable-command-block 꺼짐이면 b = 0 만
    if srv.props.command_blocks && !cmd.trim().is_empty() {
        let lines = crate::cmd::with_sender(&label, || crate::cmd::with_entity_base(pos, || crate::cmd::run_at(srv, None, &cmd, pos)));
        success = srv.stat_success.unwrap_or(if crate::cmd::failed(&lines) { 0 } else { 1 });
        // 커맨드 블록(commandblock.rs)과 같은 adc.a(eu): 번역 키 줄은 TrackOutput 이면 받은 마지막 줄 (cmd_tr::to_block),
        // 표식 없는 예전 줄은 commandBlockOutput 도 켜져 있어야
        let feedback = srv.level.rule_bool("commandBlockOutput");
        // adc.u_() = commandBlockOutput: 성공 줄을 op 들에게 "[@: 메시지]" 로 (bd.a) — 명령 블록과 같다
        if success > 0 {
            let name = cmd.split_whitespace().next().unwrap_or("").trim_start_matches('/').to_ascii_lowercase();
            for l in lines.iter().filter(|l| !l.is_empty()) {
                crate::cmd::notify_ops_send(srv, None, &label, &name, l, feedback);
            }
        }
        if track {
            out = lines
                .iter()
                .rev()
                .find(|l| !l.is_empty() && crate::cmd_tr::to_block(l, track) && (feedback || !matches!(crate::cmd_tr::parse(l), crate::cmd_tr::Line::Plain(_))))
                .map(|l| crate::commandblock::stamp(&crate::cmd_tr::component(l)));
        }
    }
    // adc.a(eu) addChatMessage: 출력이 있을 때만 h() 로 메타를 다시 보낸다
    let meta = crate::vehicle::with(|s| {
        let c = s.carts.iter_mut().find(|c| c.eid == eid)?;
        c.nbt_extra.set("SuccessCount", Tag::Int(success));
        let json = out?;
        c.nbt_extra.set("LastOutput", Tag::Str(json));
        Some(command_meta(c))
    });
    if let Some(m) = meta {
        srv.broadcast(m);
    }
}

/// C17 MC|AdvCdm 종류 1 (lm): 수레 명령 바꾸기 — adc.a(String) 이 SuccessCount 0, 출력 안 따라가면 LastOutput 지움, h()
pub fn set_command(srv: &mut Server, eid: i32, cmd: &str, track: bool) -> bool {
    let meta = crate::vehicle::with(|s| {
        let c = s.carts.iter_mut().find(|c| c.eid == eid && c.kind == CartKind::Command)?;
        c.nbt_extra.set("Command", Tag::Str(cmd.into()));
        c.nbt_extra.set("SuccessCount", Tag::Int(0));
        c.nbt_extra.set("TrackOutput", Tag::Byte(track as i8));
        if !track {
            c.nbt_extra.remove("LastOutput");
        }
        Some(command_meta(c))
    });
    let Some(m) = meta else { return false };
    srv.broadcast(m);
    true
}

fn vel(v: f64) -> i16 {
    (v.clamp(-3.9, 3.9) * 8000.0) as i16
}

/// 수레 하나 넣기 (정품 adm.d(pk))
pub fn add(srv: &mut Server, mut c: Cart) -> i32 {
    c.eid = alloc_eid();
    let eid = c.eid;
    for o in spawn_packets(&c) {
        srv.broadcast(o);
    }
    crate::vehicle::with(|s| s.carts.push(c));
    eid
}

pub fn send_all_to(srv: &Server, i: usize) {
    let pkts = crate::vehicle::with(|s| s.carts.iter().flat_map(spawn_packets).collect::<Vec<_>>());
    for o in pkts {
        srv.players[i].conn.send(o);
    }
}

// ───────── 블록·레일 도우미 ─────────

pub fn is_rail_id(id: u16) -> bool {
    matches!(id, 27 | 28 | 66 | 157)
}

fn state(srv: &Server, x: i32, y: i32, z: i32) -> u16 {
    srv.world.get(x, y, z)
}

fn id(srv: &Server, x: i32, y: i32, z: i32) -> u16 {
    state(srv, x, y, z) >> 4
}

fn is_rail(srv: &Server, x: i32, y: i32, z: i32) -> bool {
    is_rail_id(id(srv, x, y, z))
}

fn rail_shape(s: u16) -> usize {
    if s >> 4 == 66 {
        (s & 15) as usize
    } else {
        (s & 7) as usize
    }
}

/// va.c: 모양 → 두 끝 (dx, dy, dz)
const RAIL_ENDS: [[[i32; 3]; 2]; 10] = [
    [[0, 0, -1], [0, 0, 1]],
    [[-1, 0, 0], [1, 0, 0]],
    [[-1, -1, 0], [1, 0, 0]],
    [[-1, 0, 0], [1, -1, 0]],
    [[0, 0, -1], [0, -1, 1]],
    [[0, -1, -1], [0, 0, 1]],
    [[0, 0, 1], [1, 0, 0]],
    [[0, 0, 1], [-1, 0, 0]],
    [[0, 0, -1], [-1, 0, 0]],
    [[0, 0, -1], [1, 0, 0]],
];

fn normal_cube(srv: &Server, x: i32, y: i32, z: i32) -> bool {
    block::row(id(srv, x, y, z)).opaque_cube
}

/// va.k(double,double,double): 레일 위 접점 (y = 레일 높이)
fn rail_pos(srv: &Server, x: f64, y: f64, z: f64) -> Option<(f64, f64, f64)> {
    let bx = x.floor() as i32;
    let mut by = y.floor() as i32;
    let bz = z.floor() as i32;
    if is_rail(srv, bx, by - 1, bz) {
        by -= 1;
    }
    let s = state(srv, bx, by, bz);
    if !is_rail_id(s >> 4) {
        return None;
    }
    let e = RAIL_ENDS[rail_shape(s)];
    let d1 = bx as f64 + 0.5 + e[0][0] as f64 * 0.5;
    let d2 = by as f64 + 0.0625 + e[0][1] as f64 * 0.5;
    let d3 = bz as f64 + 0.5 + e[0][2] as f64 * 0.5;
    let d4 = bx as f64 + 0.5 + e[1][0] as f64 * 0.5;
    let d5 = by as f64 + 0.0625 + e[1][1] as f64 * 0.5;
    let d6 = bz as f64 + 0.5 + e[1][2] as f64 * 0.5;
    let d7 = d4 - d1;
    let d8 = (d5 - d2) * 2.0;
    let d9 = d6 - d3;
    let d0 = if d7 == 0.0 {
        z - bz as f64
    } else if d9 == 0.0 {
        x - bx as f64
    } else {
        ((x - d1) * d7 + (z - d3) * d9) * 2.0
    };
    let rx = d1 + d7 * d0;
    let rz = d3 + d9 * d0;
    let mut ry = d2 + d8 * d0;
    if d8 < 0.0 {
        ry += 1.0;
    }
    if d8 > 0.0 {
        ry += 0.5;
    }
    Some((rx, ry, rz))
}

/// 레일 모양 계산 (afe.a). powered = 그 자리가 켜져 있는지 (곡선 갈림길 결정에 쓴다)
fn shape_for(srv: &Server, x: i32, y: i32, z: i32, powered: bool, curves: bool) -> usize {
    let d = |x: i32, y: i32, z: i32| is_rail(srv, x, y, z) || is_rail(srv, x, y + 1, z) || is_rail(srv, x, y - 1, z);
    let (n, s, w, e) = (d(x, y, z - 1), d(x, y, z + 1), d(x - 1, y, z), d(x + 1, y, z));
    let mut shape: Option<usize> = None;
    if (n || s) && !w && !e {
        shape = Some(0);
    }
    if (w || e) && !n && !s {
        shape = Some(1);
    }
    if curves {
        if s && e && !n && !w {
            shape = Some(6);
        }
        if s && w && !n && !e {
            shape = Some(7);
        }
        if n && e && !s && !w {
            shape = Some(9);
        }
        if n && w && !s && !e {
            shape = Some(8);
        }
    }
    if shape.is_none() {
        if n || s {
            shape = Some(0);
        }
        if w || e {
            shape = Some(1);
        }
        if curves {
            if powered {
                if s && e {
                    shape = Some(6);
                }
                if w && s {
                    shape = Some(7);
                }
                if e && n {
                    shape = Some(9);
                }
                if n && w {
                    shape = Some(8);
                }
            } else {
                if n && w {
                    shape = Some(8);
                }
                if e && n {
                    shape = Some(9);
                }
                if w && s {
                    shape = Some(7);
                }
                if s && e {
                    shape = Some(6);
                }
            }
        }
    }
    let mut shape = shape.unwrap_or(0);
    if shape == 0 {
        if is_rail(srv, x, y + 1, z - 1) {
            shape = 4;
        }
        if is_rail(srv, x, y + 1, z + 1) {
            shape = 5;
        }
    }
    if shape == 1 {
        if is_rail(srv, x + 1, y + 1, z) {
            shape = 2;
        }
        if is_rail(srv, x - 1, y + 1, z) {
            shape = 3;
        }
    }
    shape
}

/// 놓였거나 이웃이 바뀐 레일의 모양을 다시 계산한다 (afe.c/a)
pub fn rail_added(srv: &mut Server, x: i32, y: i32, z: i32) {
    rail_update(srv, x, y, z);
}

pub fn rail_neighbor(srv: &mut Server, x: i32, y: i32, z: i32) {
    rail_update(srv, x, y, z);
}

fn rail_update(srv: &mut Server, x: i32, y: i32, z: i32) {
    let s = state(srv, x, y, z);
    let rid = s >> 4;
    if !is_rail_id(rid) {
        return;
    }
    let powered = s & 8 != 0;
    let curves = rid == 66;
    let shape = shape_for(srv, x, y, z, powered, curves);
    let mut new = (rid << 4) | shape as u16;
    if !curves {
        new |= (s & 8) as u16;
    }
    if new != s {
        tick::set_block(srv, x, y, z, new);
    }
    if rid == 27 || rid == 157 {
        update_powered(srv, x, y, z);
    }
}

/// 동력 레일(27)·작동 레일(157)의 켜짐 (ais.b: isBlockPowered 또는 8칸 안 같은 축 동력 레일)
fn update_powered(srv: &mut Server, x: i32, y: i32, z: i32) {
    let s = state(srv, x, y, z);
    let rid = s >> 4;
    if rid != 27 && rid != 157 {
        return;
    }
    let on = rail_powered(srv, x, y, z, s);
    let cur = s & 8 != 0;
    if on != cur {
        tick::set_block(srv, x, y, z, (rid << 4) | (s & 7) | if on { 8 } else { 0 });
    }
}

fn rail_powered(srv: &Server, x: i32, y: i32, z: i32, s: u16) -> bool {
    if crate::redstone_power::is_block_powered(srv, x, y, z) {
        return true;
    }
    let shape = rail_shape(s);
    // 0 north_south / 4·5 경사 north_south, 1 east_west / 2·3 경사 east_west
    let (dx, dz) = match shape {
        0 | 4 | 5 => (0, 1),
        1 | 2 | 3 => (1, 0),
        _ => return false,
    };
    for sign in [1, -1] {
        for n in 1..=8 {
            let (qx, qz) = (x + dx * sign * n, z + dz * sign * n);
            let q = state(srv, qx, y, qz);
            if q >> 4 != 27 {
                break;
            }
            if crate::redstone_power::is_block_powered(srv, qx, y, qz) {
                return true;
            }
        }
    }
    false
}

// ───────── 감지 레일 (agc) ─────────

fn carts_intersect(carts: &[Cart], x: i32, y: i32, z: i32) -> bool {
    let (x0, y0, z0, x1, y1, z1) = (x as f64 + 0.2, y as f64, z as f64 + 0.2, x as f64 + 0.8, y as f64 + 0.8, z as f64 + 0.8);
    carts.iter().any(|c| {
        !c.removed && c.x + 0.49 > x0 && c.x - 0.49 < x1 && c.y + 0.7 > y0 && c.y < y1 && c.z + 0.49 > z0 && c.z - 0.49 < z1
    })
}

/// agc.l(adm, cj) getComparatorInputOverride: 켜져 있으면 둘레(0.2 안쪽 상자)의 첫 명령 블록 수레(vc) SuccessCount,
/// 없으면 살아 있는 첫 상자·호퍼 수레(po.c — og) 의 xi.b 채움 (floor(평균 × 14) + 하나라도 있으면 1), 아니면 0
pub fn detector_comparator(srv: &Server, x: i32, y: i32, z: i32) -> i32 {
    if state(srv, x, y, z) & 8 == 0 {
        return 0;
    }
    crate::vehicle::with(|v| {
        let (x0, y0, z0, x1, y1, z1) = (x as f64 + 0.2, y as f64, z as f64 + 0.2, x as f64 + 0.8, y as f64 + 0.8, z as f64 + 0.8);
        let hit = |c: &&Cart| !c.removed && c.x + 0.49 > x0 && c.x - 0.49 < x1 && c.y + 0.7 > y0 && c.y < y1 && c.z + 0.49 > z0 && c.z - 0.49 < z1;
        if let Some(c) = v.carts.iter().filter(hit).find(|c| c.kind == CartKind::Command) {
            return c.nbt_extra.int("SuccessCount") as i32;
        }
        if let Some(c) = v.carts.iter().filter(hit).find(|c| matches!(c.kind, CartKind::Chest | CartKind::Hopper)) {
            let size = c.items.len().max(1);
            let mut total = 0.0f32;
            let mut n = 0;
            for it in c.items.iter().flatten() {
                total += it.count as f32 / it.max_stack().min(64) as f32;
                n += 1;
            }
            total /= size as f32;
            return (total * 14.0).floor() as i32 + if n > 0 { 1 } else { 0 };
        }
        0
    })
}

fn detector_update(srv: &mut Server, carts: &[Cart], x: i32, y: i32, z: i32) {
    let s = state(srv, x, y, z);
    if s >> 4 != 28 {
        return;
    }
    let on = carts_intersect(carts, x, y, z);
    if (s & 8 != 0) != on {
        tick::set_block(srv, x, y, z, (28 << 4) | (s & 7) | if on { 8 } else { 0 });
    }
    if on {
        tick::schedule(srv, x, y, z, 28, 20);
    }
}

/// agc 예약 틱 (redstone_sensor::scheduled 연결)
pub fn detector_scheduled(srv: &mut Server, x: i32, y: i32, z: i32) {
    let s = state(srv, x, y, z);
    if s >> 4 != 28 {
        return;
    }
    let on = crate::vehicle::with(|v| carts_intersect(&v.carts, x, y, z));
    if (s & 8 != 0) != on {
        tick::set_block(srv, x, y, z, (28 << 4) | (s & 7) | if on { 8 } else { 0 });
    }
    if on {
        tick::schedule(srv, x, y, z, 28, 20);
    }
}

// ───────── 틱 ─────────

pub fn tick(srv: &mut Server) {
    let mut carts = crate::vehicle::with(|s| std::mem::take(&mut s.carts));
    // ---- c1102 ---- 몹 쪽 pr.bL collideWithNearbyEntities → 수레.i(몹) (정품은 몹 틱 안에서, isrv 는 몹 틱 바로 뒤에 모아서)
    mobs_push_carts(srv, &mut carts);
    // ---- onecmd ---- 명령 수레가 kill 로 다른 수레(자기 포함)를 목록에서 빼면 칸 번호가 밀리므로 eid 차례로 돈다
    let order: Vec<i32> = carts.iter().map(|c| c.eid).collect();
    for eid0 in order {
        let Some(mut i) = carts.iter().position(|c| c.eid == eid0) else { continue };
        // ---- c1102 ---- 예전엔 수레 목록을 빼 둔 채(take) 틱을 돌려, 충돌 함수가 vehicle::with 로 본 다른 수레 목록이 늘 비어
        // 수레끼리 그냥 지나갔다. 이제 목록을 직접 넘긴다
        // ---- onecmd ---- 탄 수레 (pk.m): 탈것이 살아 있으면 ride::tick 이 pk.ak 로 돌린다, 죽었으면 끊고 보통으로
        if let Some(v) = carts[i].riding {
            if carts.iter().any(|o| o.eid == v && !o.removed) || crate::ride::alive(srv, v) {
                continue;
            }
            carts[i].riding = None;
            if crate::ride::vehicle_died_now(v) {
                continue;
            }
        }
        carts[i].mob_rider = srv.mobs.list.iter().find(|m| m.riding == Some(carts[i].eid) && !m.removed).map(|m| m.eid);
        carts[i].ent_boxes = entity_boxes(srv, &carts, i);
        let full = tick_one(srv, &mut carts[i]);
        carts[i].ent_boxes.clear();
        if carts[i].removed {
            crate::ride::note_died(carts[i].eid);
        }
        if carts[i].cmd_pending.is_some() {
            // 명령은 수레 목록을 되돌린 채 돌린다 (선택자·kill 이 수레를 보게). 그새 생긴 수레는 뒤에 붙는다
            let eid = carts[i].eid;
            crate::vehicle::with(|s| {
                let added = std::mem::take(&mut s.carts);
                s.carts = std::mem::take(&mut carts);
                s.carts.extend(added);
            });
            run_pending(srv, eid);
            carts = crate::vehicle::with(|s| std::mem::take(&mut s.carts));
            match carts.iter().position(|c| c.eid == eid) {
                Some(k) => i = k,
                None => continue,
            }
        }
        // vd.t_: super.t_() 뒤 aed.c() — 자리는 floor(수레 위치) (vd.a 익명 aed 의 b())
        if carts[i].kind == CartKind::Spawner && !carts[i].removed {
            let (sx, sy, sz) = (carts[i].x.floor() as i32, carts[i].y.floor() as i32, carts[i].z.floor() as i32);
            let t = carts[i].nbt_extra.clone();
            if let Some(d) = crate::mob::spawn::spawner_logic(srv, &t, sx, sy, sz) {
                carts[i].nbt_extra.set("Delay", Tag::Short(d as i16));
            }
        }
        if full {
            cart_collisions(&mut carts, i);
        }
    }
    // 감지 레일: 수레가 위에 있으면 켜고 20틱 예약
    for c in carts.iter() {
        if c.removed {
            continue;
        }
        let mut by = c.y.floor() as i32;
        if is_rail(srv, c.x.floor() as i32, by - 1, c.z.floor() as i32) {
            by -= 1;
        }
        let (bx, bz) = (c.x.floor() as i32, c.z.floor() as i32);
        if id(srv, bx, by, bz) == 28 {
            detector_update(srv, &carts, bx, by, bz);
        }
    }
    // 보내기
    let mut gone = Vec::new();
    for c in carts.iter_mut() {
        if c.removed {
            gone.push(c.eid);
            continue;
        }
        sync(c, srv);
    }
    carts.retain(|c| !c.removed);
    crate::vehicle::with(|s| s.carts = carts);
    if !gone.is_empty() {
        let mut d = Out::id(0x13);
        d.varint(gone.len() as i32);
        for g in &gone {
            d.varint(*g);
        }
        srv.broadcast(d);
        for g in gone {
            crate::container::close_cart(srv, g);
        }
    }
}

/// ---- c1102 ---- adm.a(pk, true) updateEntityWithOptionalForce: 엔티티 자리 ±32칸 청크가 다 올라와 있어야 t_() 를 돌린다.
/// isrv 는 청크를 작업 스레드로 늦게 올리므로, 이게 없으면 빨리 달리는 수레·보트가 아직 안 올라온 청크(공기로 읽힘)에서
/// 레일을 잃고 떨어지거나 물을 잃는다. 정품처럼 그 틱은 멈춰 기다린다
pub(crate) fn area_loaded(srv: &Server, x: f64, z: f64) -> bool {
    let (bx, bz) = (x.floor() as i32, z.floor() as i32);
    for cx in (bx - 32) >> 4..=(bx + 32) >> 4 {
        for cz in (bz - 32) >> 4..=(bz + 32) >> 4 {
            if !srv.world.is_loaded(cx, cz) {
                return false;
            }
        }
    }
    true
}

/// 돌려주는 값: t_() 를 끝까지 돌았나 (정품 va.t_ 끝의 수레끼리 충돌 고리를 돌릴지)
pub(crate) fn tick_one(srv: &mut Server, c: &mut Cart) -> bool {
    if c.removed || !area_loaded(srv, c.x, c.z) {
        return false;
    }
    c.age += 1;
    if c.fuse > 0 {
        c.fuse -= 1;
    }
    if c.fuse == 0 {
        let speed = (c.vx * c.vx + c.vz * c.vz).sqrt();
        let size = (4.0 + srv.randf() as f64 * 1.5 * speed.min(5.0)) as f32;
        crate::v5::event::set_boom("MinecartTNT"); // ---- mods v6 서버 ----
        let _ = crate::mob::explode::explode(srv, Some(c.eid), c.x, c.y, c.z, size, true);
        c.removed = true;
        return false;
    }
    if c.rolling_amp > 0 {
        c.rolling_amp -= 1;
    }
    if c.damage > 0.0 {
        c.damage -= 1.0;
    }
    if c.y < -64.0 {
        c.removed = true;
        return false;
    }
    c.prev_yaw = c.yaw;
    let (px, py, pz) = (c.x, c.y, c.z);
    // va.t_(): 중력 0.04, 레일 위면 moveAlongTrack, 아니면 moveDerailed
    c.vy -= 0.04;
    let bx = c.x.floor() as i32;
    let mut by = c.y.floor() as i32;
    let bz = c.z.floor() as i32;
    if is_rail(srv, bx, by - 1, bz) {
        by -= 1;
    }
    let s = state(srv, bx, by, bz);
    if is_rail_id(s >> 4) {
        move_along_rail(srv, c, bx, by, bz, s);
        if s >> 4 == 157 {
            activator(srv, c, s & 8 != 0);
        }
    } else {
        move_derailed(srv, c);
    }
    // 화로 수레: 연료가 있으면 켜짐 표시
    if c.kind == CartKind::Furnace {
        if c.fuel > 0 {
            c.fuel -= 1;
        }
        if c.fuel <= 0 {
            c.fuel = 0;
            c.push_x = 0.0;
            c.push_z = 0.0;
        }
    }
    // 호퍼 수레 (vf.t_): 8틱마다 위에서 하나 당김
    if c.kind == CartKind::Hopper {
        hopper_tick(srv, c);
    }
    // 진행 방향으로 yaw (va.t_)
    let dx = px - c.x;
    let dz = pz - c.z;
    if dx * dx + dz * dz > 0.001 {
        c.yaw = (dz.atan2(dx) * 180.0 / std::f64::consts::PI) as f32;
        if c.flipped {
            c.yaw += 180.0;
        }
    }
    let dyaw = wrap_degrees(c.yaw - c.prev_yaw);
    if dyaw < -170.0 || dyaw >= 170.0 {
        c.yaw += 180.0;
        c.flipped = !c.flipped;
    }
    // 수레끼리 충돌은 tick() 이 이 뒤에 (cart_collisions — va.t_ 끝의 고리)
    let _ = py;
    true
}

fn wrap_degrees(mut d: f32) -> f32 {
    d %= 360.0;
    if d >= 180.0 {
        d -= 360.0;
    }
    if d < -180.0 {
        d += 360.0;
    }
    d
}

fn move_derailed(srv: &mut Server, c: &mut Cart) {
    let max = c.max_speed();
    c.vx = c.vx.clamp(-max, max);
    c.vz = c.vz.clamp(-max, max);
    if c.on_ground {
        c.vx *= 0.5;
        c.vy *= 0.5;
        c.vz *= 0.5;
    }
    move_box(srv, c);
    if !c.on_ground {
        c.vx *= 0.95;
        c.vy *= 0.95;
        c.vz *= 0.95;
    }
}

/// va.a(cj, alz) moveAlongTrack
fn move_along_rail(srv: &mut Server, c: &mut Cart, bx: i32, by: i32, bz: i32, s: u16) {
    let rid = s >> 4;
    let mut powered = false;
    let mut unpowered = false;
    if rid == 27 {
        powered = s & 8 != 0;
        unpowered = !powered;
    }
    // ---- c1102 ---- va.a(cj,alz) 첫머리: `aui old = k(s,t,u); this.t = pos.getY()` — 높이를 레일 블록 y 로 먼저
    // 내린다. 예전엔 이걸 빠뜨려 경사에서 직전 y(블록+0.5 언저리)에 +1 을 더해 수레가 떠올랐고, 끝의 k() 가
    // 레일을 못 찾거나 엉뚱한 칸을 잡아 내리막에서 느려지고 공중에 뜨며 S18 이 연달아 나갔다 (실제 세계 x=212 내리막 실측)
    let old_rail = rail_pos(srv, c.x, c.y, c.z);
    c.y = by as f64;
    let shape = rail_shape(s);
    let slope = 0.0078125;
    match shape {
        2 => {
            c.vx -= slope;
            c.y += 1.0;
        }
        3 => {
            c.vx += slope;
            c.y += 1.0;
        }
        4 => {
            c.vz += slope;
            c.y += 1.0;
        }
        5 => {
            c.vz -= slope;
            c.y += 1.0;
        }
        _ => {}
    }
    let e = RAIL_ENDS[shape];
    let mut d1 = (e[1][0] - e[0][0]) as f64;
    let mut d2 = (e[1][2] - e[0][2]) as f64;
    let d3 = (d1 * d1 + d2 * d2).sqrt();
    let d4 = c.vx * d1 + c.vz * d2;
    if d4 < 0.0 {
        d1 = -d1;
        d2 = -d2;
    }
    let mut d5 = (c.vx * c.vx + c.vz * c.vz).sqrt();
    if d5 > 2.0 {
        d5 = 2.0;
    }
    c.vx = d5 * d1 / d3;
    c.vz = d5 * d2 / d3;
    // 탄 사람의 앞으로 입력 (pr.ba moveForward) — 0.1 밀기
    // ---- c1102 ---- 정품은 `this.l instanceof pr` — 탄 몹(pr)의 ba·y 도 같이 본다 (몹이 탄 빈 수레가 멈춰 가면 몹 쪽으로 0.1 밀림.
    // 실제 세계 사본 계측: NoAI 돼지가 탄 수레가 정품에선 되밀려 갔다)
    let rider_in = c.rider.and_then(|r| srv.players.iter().find(|p| p.eid == r).map(|p| (p.steer.1, p.yaw)))
        .or_else(|| c.mob_rider.and_then(|r| srv.mobs.list.iter().find(|m| m.eid == r).map(|m| (m.move_forward, m.yaw))));
    if let Some((forward, yaw)) = rider_in {
        {
            if forward > 0.0 {
                let r = (yaw * std::f32::consts::PI / 180.0f32) as f64; // `this.l.y * (float)Math.PI / 180.0F` 를 Math.sin/cos(double)
                let (sx, sz) = (-r.sin(), r.cos());
                if c.vx * c.vx + c.vz * c.vz < 0.01 {
                    c.vx += sx * 0.1;
                    c.vz += sz * 0.1;
                    unpowered = false;
                }
            }
        }
    }
    if unpowered {
        let sp = (c.vx * c.vx + c.vz * c.vz).sqrt();
        if sp < 0.03 {
            c.vx = 0.0;
            c.vy = 0.0;
            c.vz = 0.0;
        } else {
            c.vx *= 0.5;
            c.vy = 0.0;
            c.vz *= 0.5;
        }
    }
    // 레일 선에 x·z 맞추기
    let d11 = bx as f64 + 0.5 + e[0][0] as f64 * 0.5;
    let d12 = bz as f64 + 0.5 + e[0][2] as f64 * 0.5;
    let d13 = bx as f64 + 0.5 + e[1][0] as f64 * 0.5;
    let d14 = bz as f64 + 0.5 + e[1][2] as f64 * 0.5;
    d1 = d13 - d11;
    d2 = d14 - d12;
    let d10;
    if d1 == 0.0 {
        c.x = bx as f64 + 0.5;
        d10 = c.z - bz as f64;
    } else if d2 == 0.0 {
        c.z = bz as f64 + 0.5;
        d10 = c.x - bx as f64;
    } else {
        d10 = ((c.x - d11) * d1 + (c.z - d12) * d2) * 2.0;
    }
    c.x = d11 + d1 * d10;
    c.z = d12 + d2 * d10;
    let mut d17 = c.vx;
    let mut d18 = c.vz;
    if c.ridden() {
        d17 *= 0.75;
        d18 *= 0.75;
    }
    let max = c.max_speed();
    d17 = d17.clamp(-max, max);
    d18 = d18.clamp(-max, max);
    // ---- c1102 ---- 정품은 this.d(d17, 0.0, d18) moveEntity 로 *움직이기만* 한다 — motion(v/x) 은 그대로 두고
    // 부딪힌 축만 0 (pk.d: `if (요청 != 실제) this.v = 0`). 예전엔 ×0.75·최고속도 자른 값을 motion 에 덮어써
    // 틱마다 0.75 씩 깎여 동력 레일 탄 수레가 0.23 언저리에 머물렀다 (정품 server.jar 실측: 0.4/틱)
    let (mx, my, mz) = (c.vx, c.vy, c.vz);
    c.vx = d17;
    c.vy = 0.0;
    c.vz = d18;
    move_box(srv, c);
    c.vx = if d17 != 0.0 && c.vx == 0.0 { 0.0 } else { mx };
    c.vy = my;
    c.vz = if d18 != 0.0 && c.vz == 0.0 { 0.0 } else { mz };
    if e[0][1] != 0 && c.x.floor() as i32 - bx == e[0][0] && c.z.floor() as i32 - bz == e[0][2] {
        c.y += e[0][1] as f64;
    } else if e[1][1] != 0 && c.x.floor() as i32 - bx == e[1][0] && c.z.floor() as i32 - bz == e[1][2] {
        c.y += e[1][1] as f64;
    }
    apply_drag(c);
    // va: `if (new != null && old != null) { d20 = (old.b - new.b) * 0.05; ... }` — 내려가면 빨라지고 오르면 느려진다
    if let (Some((_, ry, _)), Some((_, oy, _))) = (rail_pos(srv, c.x, c.y, c.z), old_rail) {
        let d20 = (oy - ry) * 0.05;
        let sp = (c.vx * c.vx + c.vz * c.vz).sqrt();
        if sp > 0.0 {
            c.vx = c.vx / sp * (sp + d20);
            c.vz = c.vz / sp * (sp + d20);
        }
        c.y = ry;
    }
    let nx = c.x.floor() as i32;
    let nz = c.z.floor() as i32;
    if nx != bx || nz != bz {
        let sp = (c.vx * c.vx + c.vz * c.vz).sqrt();
        c.vx = sp * (nx - bx) as f64;
        c.vz = sp * (nz - bz) as f64;
    }
    if powered {
        let sp = (c.vx * c.vx + c.vz * c.vz).sqrt();
        if sp > 0.01 {
            let add = 0.06;
            c.vx += c.vx / sp * add;
            c.vz += c.vz / sp * add;
        } else if shape == 1 {
            if normal_cube(srv, bx - 1, by, bz) {
                c.vx = 0.02;
            } else if normal_cube(srv, bx + 1, by, bz) {
                c.vx = -0.02;
            }
        } else if shape == 0 {
            if normal_cube(srv, bx, by, bz - 1) {
                c.vz = 0.02;
            } else if normal_cube(srv, bx, by, bz + 1) {
                c.vz = -0.02;
            }
        }
    }
    // ve.a(cj,alz) 끝: 미는 방향과 속도가 반대면 지우고, 아니면 최고 속도에 맞춰 줄인다
    if c.kind == CartKind::Furnace {
        let pm = (c.push_x * c.push_x + c.push_z * c.push_z).sqrt();
        let sp = (c.vx * c.vx + c.vz * c.vz).sqrt();
        if pm > 1.0e-4 && sp > 0.001 {
            c.push_x /= pm;
            c.push_z /= pm;
            if c.push_x * c.vx + c.push_z * c.vz < 0.0 {
                c.push_x = 0.0;
                c.push_z = 0.0;
            } else {
                let f = pm / c.max_speed();
                c.push_x *= f;
                c.push_z *= f;
            }
        }
    }
    c.on_ground = true;
}

/// va.o() / vd.o() / ve.o() applyDrag
fn apply_drag(c: &mut Cart) {
    if c.kind == CartKind::Furnace {
        let d = c.push_x * c.push_x + c.push_z * c.push_z;
        if d > 1.0e-4 {
            let d = d.sqrt();
            c.push_x /= d;
            c.push_z /= d;
            c.vx *= 0.8;
            c.vy = 0.0;
            c.vz *= 0.8;
            c.vx += c.push_x;
            c.vz += c.push_z;
        } else {
            c.vx *= 0.98;
            c.vy = 0.0;
            c.vz *= 0.98;
        }
        // ve.o() 끝의 super.o() (탄 사람 없음 → 0.96)
        c.vx *= 0.96;
        c.vy = 0.0;
        c.vz *= 0.96;
    } else if c.kind == CartKind::Chest || c.kind == CartKind::Hopper {
        // vd.o(): 상자 가득률에 따라 0.98..0.99 (Container.calcRedstoneFromInventory)
        let total: i32 = c.items.iter().flatten().map(|i| i.count as i32).sum();
        let slots = c.items.len().max(1) as f64;
        let i = if total > 0 { ((total as f64 / (slots * 64.0) * 14.0).floor() as i32) + 1 } else { 0 };
        let f = 0.98 + (15 - i) as f64 * 0.001;
        c.vx *= f;
        c.vy = 0.0;
        c.vz *= f;
    } else if c.ridden() {
        c.vx *= 0.997;
        c.vy = 0.0;
        c.vz *= 0.997;
    } else {
        c.vx *= 0.96;
        c.vy = 0.0;
        c.vz *= 0.96;
    }
}

/// 작동 레일 통과 (va.a(int,int,int,boolean) 파생)
fn activator(srv: &mut Server, c: &mut Cart, powered: bool) {
    match c.kind {
        CartKind::Rideable => {
            if powered {
                if let Some(r) = c.rider.take() {
                    detach(srv, c.eid, r);
                }
                if c.rolling_amp == 0 {
                    c.rolling_dir = -c.rolling_dir;
                    c.rolling_amp = 10;
                    c.damage = 50.0;
                    c.vel_changed = true; // vg.a(int,int,int,boolean): this.ac()
                }
            }
        }
        CartKind::Tnt => {
            if powered && c.fuse < 0 {
                c.fuse = 80;
                // vi.j(): world.setEntityState(this, (byte)10) — 클라가 fuse 를 켜서 커짐·깜빡임을 그린다 (S19)
                let mut m = Out::id(0x1D);
                m.i32(c.eid).i8(10);
                srv.broadcast(m);
            }
        }
        CartKind::Hopper => {
            c.disabled = powered;
        }
        // vc.a(int,int,int,boolean): 켜진 작동 레일 위에서 4틱에 한 번 adc.a(adm)
        CartKind::Command => {
            if powered && c.age - c.cmd_last >= 4 {
                c.cmd_pending = Some((c.x, c.y, c.z));
                c.cmd_last = c.age;
            }
        }
        _ => {}
    }
}

fn hopper_tick(srv: &mut Server, c: &mut Cart) {
    let pos = (c.x.floor() as i32, c.y.floor() as i32, c.z.floor() as i32);
    if pos == c.last_pos {
        if c.cooldown > 0 {
            c.cooldown -= 1;
        }
    } else {
        c.cooldown = 0;
        c.last_pos = pos;
    }
    if c.disabled || c.cooldown > 0 {
        return;
    }
    c.cooldown = 0;
    if hopper_pull(srv, c) {
        c.cooldown = 4;
    }
}

/// vf.D() → alj.a(ali): 위 컨테이너 하나 또는 위 아이템 엔티티 하나
fn hopper_pull(srv: &mut Server, c: &mut Cart) -> bool {
    let (bx, by, bz) = (c.x.floor() as i32, c.y.floor() as i32, c.z.floor() as i32);
    if let Some(t) = crate::hopper::inventory_at(srv, bx, by + 1, bz) {
        for k in 0..t.slots.len() {
            let Some(it) = tget(&t, k) else { continue };
            let mut one = it.clone();
            one.count = 1;
            if insert_cart(c, one).is_none() {
                let mut rest = it;
                rest.count -= 1;
                tset(&t, k, if rest.count <= 0 { None } else { Some(rest) });
                return true;
            }
        }
        return false;
    }
    // alj.a(adm, x, y+1.5, z): 반경 0.5 상자의 아이템
    let (cx, cy, cz) = (c.x, c.y + 1.5, c.z);
    let mut pkts = Vec::new();
    let mut done = false;
    for e in srv.entities.iter_mut() {
        if e.removed {
            continue;
        }
        let crate::entity::Kind::Item { item, .. } = &mut e.kind else { continue };
        if !(e.x + 0.125 > cx - 0.5 && e.x - 0.125 < cx + 0.5 && e.y + 0.25 > cy - 0.5 && e.y < cy + 0.5 && e.z + 0.125 > cz - 0.5 && e.z - 0.125 < cz + 0.5) {
            continue;
        }
        match insert_cart(c, item.clone()) {
            None => {
                e.removed = true;
                done = true;
                break;
            }
            Some(left) => {
                if left.count != item.count {
                    *item = left;
                    let mut m = Out::id(0x1C);
                    m.varint(e.eid).u8((5 << 5) | 10).slot(Some(item)).u8(0x7F);
                    pkts.push(m);
                }
            }
        }
    }
    for m in pkts {
        srv.broadcast(m);
    }
    done
}

fn tget(t: &crate::hopper::Target, k: usize) -> Option<Item> {
    let (p, s) = t.slots[k];
    crate::container::tiles::get(p, s)
}
fn tset(t: &crate::hopper::Target, k: usize, v: Option<Item>) {
    let (p, s) = t.slots[k];
    crate::container::tiles::set(p, s, v);
}

/// 상자·호퍼 수레 칸에 넣기 (남은 것)
fn insert_cart(c: &mut Cart, mut it: Item) -> Option<Item> {
    for k in 0..c.items.len() {
        if it.count <= 0 {
            break;
        }
        match &mut c.items[k] {
            None => {
                c.items[k] = Some(it.clone());
                it.count = 0;
            }
            Some(h) if h.stacks_with(&it) => {
                let room = it.max_stack() - h.count as i32;
                let n = (it.count as i32).min(room);
                h.count += n as i8;
                it.count -= n as i8;
            }
            _ => {}
        }
    }
    if it.count <= 0 {
        None
    } else {
        Some(it)
    }
}

// ───────── 충돌·이동 ─────────

/// ---- c1102 ---- pk.d(double,double,double) moveEntity 1:1 (수레·보트 몫: stepHeight 0, 웅크리기·거미줄 없음).
/// 블록 충돌 상자(adm.a(pk,aug) 의 블록 부분)에 대해 y → x → z 순으로 aug.a/b/c 로 *닿는 데까지* 깎는다.
/// 예전 간단판은 갈 자리가 막히면 그 축 이동을 통째로 버려, 수레가 벽 0.2~0.3칸 앞에서 서 버리고
/// (실제 세계 x=212 내리막 끝: 정품 z=87.5, isrv 87.41) 탄 사람 밀기 0.1 이 쌓여 S12 가 0/0.1/0.2 로 오갔다.
/// 돌려주는 값: (새 x, y, z, 실제 dx, dy, dz) — 자리는 정품처럼 상자에서 다시 계산 (가운데·바닥)
/// `ents`: 엔티티 충돌 상자 (adm.a(pk,aug) 의 엔티티 부분 — 움직임 상자에 닿는 것만 쓴다)
pub(crate) fn move_clip(srv: &Server, x: f64, y: f64, z: f64, hw: f64, h: f64, dx: f64, dy: f64, dz: f64, ents: &[crate::mob::phys::Aabb]) -> (f64, f64, f64, f64, f64, f64) {
    use crate::mob::phys::Aabb;
    let mut bb = Aabb::new(x - hw, y, z - hw, x + hw, y + h, z + hw);
    let mut boxes = Vec::new();
    let sweep = bb.expand_towards(dx, dy, dz);
    crate::mob::blocks::colliding_boxes(&srv.world, &sweep, &mut boxes);
    boxes.extend(ents.iter().filter(|e| e.intersects(&sweep)).copied());
    let mut ay = dy;
    for b in &boxes {
        ay = b.calc_y(&bb, ay);
    }
    bb = bb.offset(0.0, ay, 0.0);
    let mut ax = dx;
    for b in &boxes {
        ax = b.calc_x(&bb, ax);
    }
    bb = bb.offset(ax, 0.0, 0.0);
    let mut az = dz;
    for b in &boxes {
        az = b.calc_z(&bb, az);
    }
    bb = bb.offset(0.0, 0.0, az);
    ((bb.min.x + bb.max.x) / 2.0, bb.min.y, (bb.min.z + bb.max.z) / 2.0, ax, ay, az)
}

/// pk.d 뒤처리: 부딪힌 축 motion 0, onGround = 세로로 막혔고 내려가던 중 (pk.java 501-525)
fn move_box(srv: &mut Server, c: &mut Cart) {
    let (hw, h) = (c.half_width(), c.height());
    let (vx, vy, vz) = (c.vx, c.vy, c.vz);
    let (nx, ny, nz, ax, ay, az) = move_clip(srv, c.x, c.y, c.z, hw, h, vx, vy, vz, &c.ent_boxes);
    c.x = nx;
    c.y = ny;
    c.z = nz;
    c.on_ground = vy != ay && vy < 0.0;
    if vx != ax {
        c.vx = 0.0;
    }
    if vy != ay {
        c.vy = 0.0;
    }
    if vz != az {
        c.vz = 0.0;
    }
}

// ───────── ---- c1102 ---- 엔티티 충돌 (va.i applyEntityCollision · va.t_ 끝 고리 · pr.bL · va.j) ─────────

/// va.i(pk) 앞부분의 밀어내는 양: (상대 − 나) 방향, 거리 역수(최대 1) × 0.1F × (1 − U) × 0.5. 너무 가까우면(제곱 < 1.0E-4F) None.
/// ns.a(double) 은 float 로 돌려준다
fn coll_push(tx: f64, tz: f64, ox: f64, oz: f64) -> Option<(f64, f64)> {
    let (mut dx, mut dz) = (ox - tx, oz - tz);
    let d2 = dx * dx + dz * dz;
    if d2 < 1.0e-4f32 as f64 {
        return None;
    }
    let d = (d2.sqrt() as f32) as f64;
    dx /= d;
    dz /= d;
    let f = (1.0 / d).min(1.0);
    dx *= f;
    dz *= f;
    dx *= 0.1f32 as f64;
    dz *= 0.1f32 as f64;
    // U entityCollisionReduction = 0 → × 1.0F
    dx *= 0.5;
    dz *= 0.5;
    Some((dx, dz))
}

/// aui.a() normalize (길이는 ns.a → float)
fn norm_xz(x: f64, z: f64) -> (f64, f64) {
    let d = ((x * x + z * z).sqrt() as f32) as f64;
    if d < 1.0e-4 {
        (0.0, 0.0)
    } else {
        (x / d, z / d)
    }
}

/// va.i(pk) — 상대가 수레일 때 (this = t, ☃ = o). 정품 그대로: 이쪽 yaw 방향과 맞닿는 방향이 0.8 보다 비스듬하면 아무것도 안 함,
/// 화로 수레는 상대만 0.2 로 줄이고 밀어 주며(0.95), 둘 다 같은 종류면 속도 평균을 나눠 갖고 서로 밀어낸다
fn cart_hits_cart(t: &mut Cart, o: &mut Cart) {
    if o.removed || t.removed {
        return;
    }
    let Some((dx, dz)) = coll_push(t.x, t.z, o.x, o.z) else { return };
    let a = norm_xz(o.x - t.x, o.z - t.z);
    let r = t.yaw * std::f32::consts::PI / 180.0f32;
    let b = norm_xz(crate::mob::phys::mc_cos(r) as f64, crate::mob::phys::mc_sin(r) as f64);
    if (a.0 * b.0 + a.1 * b.1).abs() < 0.8f32 as f64 {
        return;
    }
    let (f02, f095) = (0.2f32 as f64, 0.95f32 as f64);
    let (mut sx, mut sz) = (o.vx + t.vx, o.vz + t.vz);
    let (of, tf) = (o.kind == CartKind::Furnace, t.kind == CartKind::Furnace);
    if of && !tf {
        t.vx *= f02;
        t.vz *= f02;
        t.vx += o.vx - dx;
        t.vz += o.vz - dz;
        o.vx *= f095;
        o.vz *= f095;
    } else if !of && tf {
        o.vx *= f02;
        o.vz *= f02;
        o.vx += t.vx + dx;
        o.vz += t.vz + dz;
        t.vx *= f095;
        t.vz *= f095;
    } else {
        sx /= 2.0;
        sz /= 2.0;
        t.vx *= f02;
        t.vz *= f02;
        t.vx += sx - dx;
        t.vz += sz - dz;
        o.vx *= f02;
        o.vz *= f02;
        o.vx += sx + dx;
        o.vz += sz + dz;
    }
    // pk.g addVelocity → ai (추적기를 이번 틱에)
    t.airborne = true;
    o.airborne = true;
}

/// va.i(pk) — 상대가 수레가 아닌 엔티티(플레이어·몹)일 때 밀기만: 수레는 −d, 상대는 +d/4 (돌려줌)
fn entity_hits_cart(t: &mut Cart, ox: f64, oz: f64) -> Option<(f64, f64)> {
    let (dx, dz) = coll_push(t.x, t.z, ox, oz)?;
    t.vx -= dx;
    t.vz -= dz;
    t.airborne = true;
    Some((dx / 4.0, dz / 4.0))
}

/// va.t_ 끝: `for e in o.b(this, aR().b(0.2F, 0, 0.2F)) if e != l && e.ae() && e instanceof va → e.i(this)`
fn cart_collisions(carts: &mut [Cart], i: usize) {
    if carts[i].removed {
        return;
    }
    let reach = carts[i].bb().grow(0.2f32 as f64, 0.0, 0.2f32 as f64);
    for j in 0..carts.len() {
        if j == i || carts[j].removed || !reach.intersects(&carts[j].bb()) {
            continue;
        }
        let (me, other) = if i < j {
            let (a, b) = carts.split_at_mut(j);
            (&mut a[i], &mut b[0])
        } else {
            let (a, b) = carts.split_at_mut(i);
            (&mut b[0], &mut a[j])
        };
        // e.i(this): this = 상대(e), 인자 = 나
        cart_hits_cart(other, me);
    }
}

/// adm.a(pk, aug) 의 엔티티 부분을 이 수레 몫으로 미리 모은다: 남의 S()(보트) + va.j(e)(밀리는 엔티티 e.ae() 의 상자).
/// 탄 엔티티(l)·탄 탈것(m)은 뺀다. 움직이는 양이 틱당 0.4 를 넘지 않으니 3칸 안만
fn entity_boxes(srv: &Server, carts: &[Cart], i: usize) -> Vec<crate::mob::phys::Aabb> {
    use crate::mob::phys::Aabb;
    let c = &carts[i];
    let near = |x: f64, z: f64| (x - c.x).abs() < 4.0 && (z - c.z).abs() < 4.0;
    let mut v = Vec::new();
    for (j, o) in carts.iter().enumerate() {
        if j != i && !o.removed && near(o.x, o.z) {
            v.push(o.bb());
        }
    }
    crate::vehicle::with(|s| {
        for b in s.boats.iter() {
            if !b.removed && near(b.x, b.z) {
                v.push(Aabb::new(b.x - 0.75, b.y, b.z - 0.75, b.x + 0.75, b.y + 0.6, b.z + 0.75));
            }
        }
    });
    for m in srv.mobs.list.iter() {
        if !m.removed && m.alive() && Some(m.eid) != c.mob_rider && near(m.b.pos.x, m.b.pos.z) {
            v.push(m.b.bb);
        }
    }
    for p in srv.players.iter() {
        if p.joined && !p.dead && Some(p.eid) != c.rider && near(p.x, p.z) {
            v.push(p.bb());
        }
    }
    v
}

/// pr.bL (몹): `o.a(this, aR().b(0.2F,0,0.2F), …ae())` 안의 수레마다 수레.i(몹).
/// 수레.i(몹): 탈 수 있는 수레가 움직이고(속도² > 0.01) 비어 있고, 몹이 플레이어·철 골렘이 아니고 아무것도 안 탔으면 태운다. 그리고 밀기.
/// 박쥐(tk.bL)는 밀지 않는다
fn mobs_push_carts(srv: &mut Server, carts: &mut [Cart]) {
    use crate::mob::kinds::Kind;
    let mut mounts: Vec<(i32, i32)> = Vec::new();
    for mi in 0..srv.mobs.list.len() {
        let m = &srv.mobs.list[mi];
        if m.removed || !m.alive() || m.kind == Kind::Bat {
            continue;
        }
        let reach = m.b.bb.grow(0.2f32 as f64, 0.0, 0.2f32 as f64);
        let (meid, mx, mz, golem, riding) = (m.eid, m.b.pos.x, m.b.pos.z, m.kind == Kind::IronGolem, m.riding);
        for c in carts.iter_mut() {
            if c.removed || !reach.intersects(&c.bb()) {
                continue;
            }
            let mob_rider = srv.mobs.list.iter().find(|o| o.riding == Some(c.eid) && !o.removed).map(|o| o.eid);
            if mob_rider == Some(meid) {
                continue; // ☃ != this.l
            }
            let taken = mounts.iter().any(|&(_, v)| v == c.eid) || mounts.iter().any(|&(r, _)| r == meid);
            if !golem
                && c.kind == CartKind::Rideable
                && c.vx * c.vx + c.vz * c.vz > 0.01
                && c.rider.is_none()
                && mob_rider.is_none()
                && riding.is_none()
                && !taken
            {
                mounts.push((meid, c.eid));
            }
            if let Some((ax, az)) = entity_hits_cart(c, mx, mz) {
                let m = &mut srv.mobs.list[mi];
                m.b.vel.x += ax;
                m.b.vel.z += az;
                m.b.air_borne = true;
            }
        }
    }
    for (r, v) in mounts {
        crate::mob::mount(srv, r, v);
    }
}

/// pr.bL (플레이어, 서버 lm.a(ip) → lf.l() 안): 플레이어 상자(0.6×1.8)를 0.2 넓혀 닿는 수레마다 수레.i(플레이어).
/// 플레이어(wn)는 태우지 않고 밀기만 — 수레 −d, 플레이어 +d/4 (돌려줌). 자기가 탄 수레는 뺀다(☃ != this.l).
/// 정품 클라 pr.m 의 bL 은 `!o.D` 라 클라에서는 안 돈다 — 미는 건 서버만
pub fn player_push_carts(peid: i32, x: f64, y: f64, z: f64) -> (f64, f64) {
    use crate::mob::phys::Aabb;
    let reach = Aabb::new(x - 0.3, y, z - 0.3, x + 0.3, y + 1.8, z + 0.3).grow(0.2f32 as f64, 0.0, 0.2f32 as f64);
    let mut add = (0.0, 0.0);
    crate::vehicle::with(|s| {
        for c in s.carts.iter_mut() {
            if c.removed || c.rider == Some(peid) || !reach.intersects(&c.bb()) {
                continue;
            }
            if let Some((ax, az)) = entity_hits_cart(c, x, z) {
                add.0 += ax;
                add.1 += az;
            }
        }
    });
    add
}

/// 정품 lh.a(List) (lh.java:59-196) — crate::track. la.a(pk) 가 수레에 준 값: 주기 3, 속도 보냄.
/// 예전에는 1/32 자리가 바뀔 때마다 틱마다 S18 텔레포트 + S12 를 보냈다. 클라 수레 va.a(…) 는 받을 때마다
/// 보간 단계를 posRotationIncrements + 2 = 5 로 새로 잡아 목표를 따라가는데, 틱마다 텔레포트가 오면 보간이 끝나기 전에
/// 계속 다시 시작되고 S12 가 그때마다 motion 을 덮어써 탄 사람 시점이 들쭉날쭉했다(c1102 계측).
/// pitch: 서버 va.t_ 는 늘 `this.z = 0.0F` (va.java:249) 라 0 이 정품 그대로다.
/// 데이터 감시: 17·18·19 가 바뀌면(때림·작동 레일·틱마다 줄기) 그 틱 추적을 앞당기고 lh.b() 처럼 위치 패킷 뒤에 S1C (lh.java:94, 152).
fn sync(c: &mut Cart, srv: &Server) {
    let cur = (c.rolling_amp, c.rolling_dir, c.damage);
    // ve(화로 수레) 16: 연료가 있으면 1 (ve.i(boolean))
    let fuel = (c.kind == CartKind::Furnace && (c.fuel > 0) != c.sent_fuel).then_some(c.fuel > 0);
    let meta = if cur != c.meta_sent || fuel.is_some() {
        let mut m = Out::id(0x1C);
        m.varint(c.eid);
        if let Some(on) = fuel {
            m.u8(16).i8(on as i8);
            c.sent_fuel = on;
        }
        if cur.0 != c.meta_sent.0 {
            m.u8((2 << 5) | 17).i32(cur.0);
        }
        if cur.1 != c.meta_sent.1 {
            m.u8((2 << 5) | 18).i32(cur.1);
        }
        if cur.2 != c.meta_sent.2 {
            m.u8((3 << 5) | 19).f32(cur.2);
        }
        m.u8(0x7F);
        c.meta_sent = cur;
        Some(m)
    } else {
        None
    };
    let snap = crate::track::Snap { eid: c.eid, pos: (c.x, c.y, c.z), yaw: c.yaw, pitch: 0.0, vel: (c.vx, c.vy, c.vz), on_ground: c.on_ground };
    if c.trk.tick(srv, &snap, c.airborne, meta, c.vel_changed) {
        c.airborne = false;
    }
    c.vel_changed = false;
}

// ───────── 조종·타기 ─────────

fn mount(srv: &mut Server, i: usize, eid: i32) {
    let peid = srv.players[i].eid;
    crate::vehicle::with(|s| {
        if let Some(c) = s.carts.iter_mut().find(|c| c.eid == eid) {
            c.rider = Some(peid);
        }
    });
    srv.players[i].vehicle = Some(eid);
    srv.players[i].steer = (0.0, 0.0, false);
    let mut o = Out::id(0x1B);
    o.i32(peid).i32(eid).u8(0);
    srv.broadcast(o);
}

/// S1B 로 내리고, 플레이어를 옆에 세운다
fn detach(srv: &mut Server, eid: i32, peid: i32) {
    let mut o = Out::id(0x1B);
    o.i32(peid).i32(-1).u8(0);
    srv.broadcast(o);
    let Some(pi) = srv.players.iter().position(|p| p.eid == peid) else { return };
    srv.players[pi].vehicle = None;
    srv.players[pi].steer = (0.0, 0.0, false);
    let pos = crate::vehicle::with(|s| s.carts.iter().find(|c| c.eid == eid).map(|c| (c.x, c.y, c.z, c.yaw)));
    if let Some((x, y, z, yaw)) = pos {
        let (ox, oz) = ((yaw as f64).to_radians().sin() * 1.2, (yaw as f64).to_radians().cos() * 1.2);
        srv.players[pi].x = x + ox;
        srv.players[pi].y = y;
        srv.players[pi].z = z + oz;
        srv.teleport(pi, None);
    }
}

/// 다른 곳(차원 이동·접속 끊김)에서 부르는 내리기
pub fn force_dismount(srv: &mut Server, eid: i32, peid: i32) {
    let has = crate::vehicle::with(|s| s.carts.iter().any(|c| c.eid == eid && c.rider == Some(peid)));
    if has {
        crate::vehicle::with(|s| {
            if let Some(c) = s.carts.iter_mut().find(|c| c.eid == eid) {
                c.rider = None;
            }
        });
        detach(srv, eid, peid);
    }
}

/// 자리 옮기기 없이 기수만 뗀다 (차원 이동·접속 끊김 — detach 의 S08 을 보내지 않는다)
pub fn clear_rider(srv: &mut Server, eid: i32, peid: i32) {
    let had = crate::vehicle::with(|s| {
        if let Some(c) = s.carts.iter_mut().find(|c| c.eid == eid && c.rider == Some(peid)) {
            c.rider = None;
            true
        } else {
            false
        }
    });
    if had {
        let mut o = Out::id(0x1B);
        o.i32(peid).i32(-1).u8(0);
        srv.broadcast(o);
    }
}

pub fn steer(srv: &mut Server, i: usize, eid: i32, _side: f32, _forward: f32, _jumping: bool, sneaking: bool) {
    if sneaking {
        let peid = srv.players[i].eid;
        force_dismount(srv, eid, peid);
        return;
    }
    // 앞 입력은 players[i].steer 에 이미 들어 있다 (more2::steer). 레일 이동이 읽는다.
    let _ = (srv, i, eid);
}

/// C02 처리. 0 = 우클릭, 1 = 때리기
pub fn use_entity(srv: &mut Server, i: usize, target: i32, action: i32) -> bool {
    let found = crate::vehicle::with(|s| s.carts.iter().find(|c| c.eid == target).map(|c| (c.kind, c.rider)));
    let Some((kind, rider)) = found else { return false };
    let peid = srv.players[i].eid;
    if action == 0 {
        match kind {
            CartKind::Rideable => {
                if rider.is_some() {
                    return true;
                }
                mount(srv, i, target);
                true
            }
            CartKind::Chest | CartKind::Hopper => {
                open_container(srv, i, target);
                true
            }
            CartKind::Furnace => {
                furnace_fuel(srv, i, target);
                true
            }
            CartKind::Command => true,
            _ => false,
        }
    } else if action == 1 {
        if srv.players[i].spectator() {
            return true;
        }
        let dmg = crate::items::player_attack_damage(srv, i, srv.players[i].inv.held_item()) + crate::enchant::damage_bonus(srv.players[i].inv.held_item(), false, false);
        srv.players[i].exhaustion += 0.3;
        hurt_cart(srv, i, target, dmg, peid);
        true
    } else {
        false
    }
}

fn hurt_cart(srv: &mut Server, i: usize, eid: i32, amount: f32, peid: i32) {
    let creative = srv.players[i].creative();
    let mut destroy = false;
    let mut rider = None;
    crate::vehicle::with(|s| {
        if let Some(c) = s.carts.iter_mut().find(|c| c.eid == eid) {
            c.rolling_dir = -c.rolling_dir;
            c.rolling_amp = 10;
            c.damage += amount * 10.0;
            rider = c.rider;
            if creative || c.damage > 40.0 {
                destroy = true;
            }
        }
    });
    // ---- c1102 ---- S1C 는 추적기(sync)가 위치 패킷과 함께 보낸다 (lh.b()). va.a(ow,f) 의 ac() → velocityChanged
    crate::vehicle::with(|s| {
        if let Some(c) = s.carts.iter_mut().find(|c| c.eid == eid) {
            c.vel_changed = true;
        }
    });
    if let Some(r) = rider {
        crate::vehicle::with(|s| {
            if let Some(c) = s.carts.iter_mut().find(|c| c.eid == eid) {
                c.rider = None;
            }
        });
        detach(srv, eid, r);
    }
    if destroy {
        destroy_cart(srv, eid, creative);
    }
    let _ = peid;
}

/// 수레 부서짐: 아이템 떨굼 (va.a(ow) + 파생)
pub fn destroy_cart(srv: &mut Server, eid: i32, no_drops: bool) {
    let cart = crate::vehicle::with(|s| {
        let k = s.carts.iter().position(|c| c.eid == eid)?;
        let mut c = s.carts.remove(k);
        c.removed = true;
        Some(c)
    });
    let Some(mut c) = cart else { return };
    if let Some(r) = c.rider.take() {
        detach(srv, eid, r);
    }
    if !no_drops && srv.level.rule_bool("doEntityDrops") {
        let (x, y, z) = (c.x, c.y, c.z);
        let mut drop = |it: Item| crate::entity::spawn_item(srv, x, y, z, it, false);
        // va.a: 광산 수레 (이름표 있으면 이름 붙은 수레)
        let mut cart_item = Item::new(328, 1, 0);
        if !c.custom_name.is_empty() {
            let mut d = Compound::new();
            d.set("Name", Tag::Str(c.custom_name.clone()));
            let mut tag = Compound::new();
            tag.set("display", Tag::Compound(d));
            cart_item.tag = Some(tag);
        }
        drop(cart_item);
        match c.kind {
            CartKind::Chest => {
                for it in c.items.drain(..).flatten() {
                    drop(it);
                }
                drop(Item::new(54, 1, 0));
            }
            CartKind::Furnace => drop(Item::new(61, 1, 0)),
            CartKind::Tnt => drop(Item::new(46, 1, 0)),
            CartKind::Hopper => {
                for it in c.items.drain(..).flatten() {
                    drop(it);
                }
                drop(Item::new(154, 1, 0));
            }
            _ => {}
        }
    }
    let mut d = Out::id(0x13);
    d.varint(1).varint(eid);
    srv.broadcast(d);
    crate::container::close_cart(srv, eid);
}

/// ---- c1102 ---- /replaceitem entity 의 vb.d(int, zx): 상자·호퍼 수레 칸에 넣기
pub fn set_slot(eid: i32, slot: i32, item: Option<Item>) -> bool {
    crate::vehicle::with(|s| {
        let Some(c) = s.carts.iter_mut().find(|c| c.eid == eid && !c.removed) else { return false };
        if !matches!(c.kind, CartKind::Chest | CartKind::Hopper) || slot < 0 || slot as usize >= c.items.len() {
            return false;
        }
        c.items[slot as usize] = item;
        true
    })
}

/// ---- c1102 ---- /kill 의 pk.G() onKillCommand = J() setDead: 수레 아이템은 안 떨군다. 상자·호퍼 수레(vd.J)는 b(기본 참)라 안의 것을 쏟는다
/// (doEntityDrops 와 무관 — oi.a 를 바로 부름). 탄 사람은 pk.J 뒤 다음 틱 내리기와 같게 바로 내린다
pub fn kill(srv: &mut Server, eid: i32) -> bool {
    let cart = crate::vehicle::with(|s| {
        let k = s.carts.iter().position(|c| c.eid == eid && !c.removed)?;
        let mut c = s.carts.remove(k);
        c.removed = true;
        Some(c)
    });
    let Some(mut c) = cart else { return false };
    if let Some(r) = c.rider.take() {
        detach(srv, eid, r);
    }
    if matches!(c.kind, CartKind::Chest | CartKind::Hopper) {
        let (x, y, z) = (c.x, c.y, c.z);
        for it in c.items.drain(..).flatten() {
            crate::entity::spawn_item(srv, x, y, z, it, false);
        }
    }
    let mut d = Out::id(0x13);
    d.varint(1).varint(eid);
    srv.broadcast(d);
    crate::container::close_cart(srv, eid);
    true
}

/// 화로 수레에 석탄 넣기 (ve.e(wn)): 3600틱, 민 방향 = 플레이어 쪽
fn furnace_fuel(srv: &mut Server, i: usize, eid: i32) {
    let held = srv.players[i].inv.held_item().cloned();
    let Some(it) = held else { return };
    if it.id != 263 {
        return;
    }
    if !srv.players[i].creative() {
        let slot = srv.players[i].inv.held;
        if let Some(h) = &mut srv.players[i].inv.main[slot] {
            h.count -= 1;
            if h.count <= 0 {
                srv.players[i].inv.main[slot] = None;
            }
        }
        srv.send_slot(i, 36 + slot as i16);
    }
    let (px, pz) = (srv.players[i].x, srv.players[i].z);
    crate::vehicle::with(|s| {
        if let Some(c) = s.carts.iter_mut().find(|c| c.eid == eid) {
            c.fuel += 3600;
            c.push_x = c.x - px;
            c.push_z = c.z - pz;
        }
    });
}

// ───────── 창 (상자·호퍼) ─────────

pub fn open_container(srv: &mut Server, i: usize, eid: i32) {
    let kind = crate::vehicle::with(|s| s.carts.iter().find(|c| c.eid == eid).map(|c| c.kind));
    match kind {
        Some(CartKind::Chest) => crate::container::open_cart(srv, i, eid, crate::container::Kind::CartChest, 27),
        Some(CartKind::Hopper) => crate::container::open_cart(srv, i, eid, crate::container::Kind::CartHopper, 5),
        _ => {}
    }
}

pub fn slot_get(eid: i32, k: usize) -> Option<Item> {
    crate::vehicle::with(|s| s.carts.iter().find(|c| c.eid == eid).and_then(|c| c.items.get(k).cloned().flatten()))
}

pub fn slot_set(eid: i32, k: usize, v: Option<Item>) {
    crate::vehicle::with(|s| {
        if let Some(c) = s.carts.iter_mut().find(|c| c.eid == eid) {
            if k < c.items.len() {
                c.items[k] = v;
            }
        }
    });
}

pub fn exists(eid: i32) -> bool {
    crate::vehicle::with(|s| s.carts.iter().any(|c| c.eid == eid))
}

pub fn custom_name(eid: i32) -> Option<String> {
    crate::vehicle::with(|s| s.carts.iter().find(|c| c.eid == eid).map(|c| c.custom_name.clone()).filter(|n| !n.is_empty()))
}

pub fn cart_pos(eid: i32) -> Option<(f64, f64, f64)> {
    crate::vehicle::with(|s| s.carts.iter().find(|c| c.eid == eid).map(|c| (c.x, c.y, c.z)))
}

// ───────── 아이템으로 설치 ─────────

fn kind_of_item(item: i16) -> Option<CartKind> {
    Some(match item {
        328 => CartKind::Rideable,
        342 => CartKind::Chest,
        343 => CartKind::Furnace,
        407 => CartKind::Tnt,
        408 => CartKind::Hopper,
        422 => CartKind::Command,
        _ => return None,
    })
}

/// 발사기 aad.a(cn): 수레 아이템이면 그 종류
pub fn is_cart_item(item: i16) -> bool {
    kind_of_item(item).is_some()
}

/// 레일 상태가 비탈 (afe.b.c() isAscending: 모양 2..=5)
pub fn rail_ascending(state: u16) -> bool {
    matches!(rail_shape(state), 2 | 3 | 4 | 5)
}

/// va.a(adm, x, y, z, 종류) + 이름표(zx.s() → a(q())) — 발사기 aad 가 쓴다
pub fn spawn_item_cart(srv: &mut Server, held: &Item, x: f64, y: f64, z: f64) -> Option<i32> {
    let kind = kind_of_item(held.id)?;
    let mut c = Cart::new(0, kind, x, y, z);
    if let Some(tag) = &held.tag {
        if let Some(name) = tag.compound("display").and_then(|d| d.get("Name")).and_then(|n| n.str()) {
            c.custom_name = name.to_string();
        }
    }
    Some(add(srv, c))
}

/// aad.a(adm, cj, ...) / ItemMinecart.onItemUse: 레일을 누르면 그 자리에 수레
pub fn use_item_on_rail(srv: &mut Server, i: usize, held: &Item, x: i32, y: i32, z: i32) -> bool {
    let Some(kind) = kind_of_item(held.id) else { return false };
    let s = state(srv, x, y, z);
    if !is_rail_id(s >> 4) {
        return false;
    }
    let shape = rail_shape(s);
    let dy = 0.0625 + if matches!(shape, 2 | 3 | 4 | 5) { 0.5 } else { 0.0 };
    let mut c = Cart::new(0, kind, x as f64 + 0.5, y as f64 + dy, z as f64 + 0.5);
    // 아이템 이름표 → CustomName
    if let Some(tag) = &held.tag {
        if let Some(name) = tag.compound("display").and_then(|d| d.get("Name")).and_then(|n| n.str()) {
            c.custom_name = name.to_string();
        }
    }
    add(srv, c);
    if !srv.players[i].creative() {
        let slot = srv.players[i].inv.held;
        if let Some(h) = &mut srv.players[i].inv.main[slot] {
            h.count -= 1;
            if h.count <= 0 {
                srv.players[i].inv.main[slot] = None;
            }
        }
        srv.send_slot(i, 36 + slot as i16);
    }
    true
}

// ───────── 저장·불러오기 (청크 Entities) ─────────

pub fn is_save_id(s: &str) -> bool {
    matches!(
        s,
        "Minecart" | "MinecartRideable" | "MinecartChest" | "MinecartFurnace" | "MinecartTNT" | "MinecartSpawner" | "MinecartHopper" | "MinecartCommandBlock"
    )
}

fn list_f64(c: &Compound, k: &str) -> Vec<f64> {
    c.list(k).iter().map(|v| v.float().unwrap_or(0.0)).collect()
}

pub fn load_tag(srv: &mut Server, t: &Compound) -> Option<i32> {
    let kind = if t.str("id") == "Minecart" {
        CartKind::from_ordinal(t.int("Type") as i32)
    } else {
        match t.str("id") {
            "MinecartChest" => CartKind::Chest,
            "MinecartFurnace" => CartKind::Furnace,
            "MinecartTNT" => CartKind::Tnt,
            "MinecartSpawner" => CartKind::Spawner,
            "MinecartHopper" => CartKind::Hopper,
            "MinecartCommandBlock" => CartKind::Command,
            _ => CartKind::Rideable,
        }
    };
    let pos = list_f64(t, "Pos");
    if pos.len() != 3 {
        return None;
    }
    let mut c = Cart::new(0, kind, pos[0], pos[1], pos[2]);
    let mot = list_f64(t, "Motion");
    if mot.len() == 3 {
        c.vx = mot[0];
        c.vy = mot[1];
        c.vz = mot[2];
    }
    let rot = list_f64(t, "Rotation");
    if rot.len() == 2 {
        c.yaw = rot[0] as f32;
        c.prev_yaw = c.yaw;
    }
    c.on_ground = t.boolean("OnGround");
    c.custom_name = t.str("CustomName").to_string();
    if t.has("Fuel") {
        c.fuel = t.int("Fuel") as i32;
    }
    c.push_x = t.float("PushX");
    c.push_z = t.float("PushZ");
    if t.has("TNTFuse") {
        c.fuse = t.int("TNTFuse") as i32;
    }
    c.cooldown = t.int("TransferCooldown") as i32;
    for tag in t.list("Items") {
        let Some(it) = tag.compound() else { continue };
        let slot = (it.int("Slot") & 255) as usize;
        if slot < c.items.len() {
            c.items[slot] = Item::from_nbt(it);
        }
    }
    c.nbt_extra = t.clone();
    Some(add(srv, c))
}

pub(crate) fn write_tag(c: &Cart) -> Compound {
    let mut t = c.nbt_extra.clone();
    t.remove("Riding");
    t.set("id", Tag::Str(c.kind.save_id().into()));
    t.set("Pos", Tag::doubles(&[c.x, c.y, c.z]));
    t.set("Motion", Tag::doubles(&[c.vx, c.vy, c.vz]));
    t.set("Rotation", Tag::floats(&[c.yaw, 0.0]));
    t.set("FallDistance", Tag::Float(0.0));
    t.set("Fire", Tag::Short(0));
    t.set("Air", Tag::Short(300));
    t.set("OnGround", Tag::Byte(c.on_ground as i8));
    if !t.has("Dimension") {
        t.set("Dimension", Tag::Int(0));
    }
    if !c.custom_name.is_empty() {
        t.set("CustomName", Tag::Str(c.custom_name.clone()));
    }
    if !c.items.is_empty() {
        let list: Vec<Tag> = c.items.iter().enumerate().filter_map(|(k, it)| it.as_ref().map(|it| Tag::Compound(it.to_nbt(Some(k as i8))))).collect();
        t.set("Items", Tag::List(10, list));
    }
    match c.kind {
        CartKind::Furnace => {
            t.set("PushX", Tag::Double(c.push_x));
            t.set("PushZ", Tag::Double(c.push_z));
            t.set("Fuel", Tag::Short(c.fuel as i16));
        }
        CartKind::Tnt => t.set("TNTFuse", Tag::Int(c.fuse)),
        CartKind::Hopper => t.set("TransferCooldown", Tag::Int(c.cooldown)),
        _ => {}
    }
    t
}

fn entities_mut(c: &mut crate::chunk::Chunk) -> &mut Vec<Tag> {
    if !matches!(c.extra.get("Entities"), Some(Tag::List(..))) {
        c.extra.set("Entities", Tag::List(10, vec![]));
    }
    match c.extra.get_mut("Entities") {
        Some(Tag::List(ty, v)) => {
            *ty = 10;
            v
        }
        _ => unreachable!(),
    }
}

pub fn store_all(srv: &mut Server) {
    // 정품 pk.d(dn) writeToNBTOptional: riddenByEntity 가 있으면 청크 목록에서 건너뛴다.
    // 탄 쪽(기수)의 NBT 에 "Riding" = 이 수레 로 들어간다 (플레이어면 playerdata).
    // ---- onecmd ---- 수레가 무엇을 타면 그 "Riding" 사슬도 (ride::node), 일반 탄 쪽이 타고 있어도 건너뛴다
    let list: Vec<(i32, f64, f64)> = crate::vehicle::with(|s| s.carts.iter().filter(|c| !c.removed && c.rider.is_none()).map(|c| (c.eid, c.x, c.z)).collect());
    let mut out = Vec::new();
    for (eid, x, z) in list {
        if crate::vehicle::has_mob_rider(srv, eid) || crate::ride::is_ridden(srv, eid) {
            continue;
        }
        let k = ((x.floor() as i32) >> 4, (z.floor() as i32) >> 4);
        if let Some(t) = crate::ride::node(srv, eid) {
            out.push((k, Tag::Compound(t)));
        }
    }
    for (k, t) in out {
        if let Some(ch) = srv.world.chunks.get_mut(&k) {
            entities_mut(ch).push(t);
            ch.dirty = true;
        }
    }
}

pub fn after_store(srv: &mut Server) {
    crate::vehicle::with(|s| {
        for c in s.carts.iter_mut() {
            let k = ((c.x.floor() as i32) >> 4, (c.z.floor() as i32) >> 4);
            if !srv.world.chunks.contains_key(&k) {
                c.removed = true;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rail_shape_table_matches_va_c() {
        // va.c 표: 0 north_south, 1 east_west, 2·3·4·5 경사, 6 south_east … 9 north_east
        assert_eq!(RAIL_ENDS[0], [[0, 0, -1], [0, 0, 1]]);
        assert_eq!(RAIL_ENDS[1], [[-1, 0, 0], [1, 0, 0]]);
        assert_eq!(RAIL_ENDS[2], [[-1, -1, 0], [1, 0, 0]]);
        assert_eq!(RAIL_ENDS[3], [[-1, 0, 0], [1, -1, 0]]);
        assert_eq!(RAIL_ENDS[4], [[0, 0, -1], [0, -1, 1]]);
        assert_eq!(RAIL_ENDS[5], [[0, -1, -1], [0, 0, 1]]);
        assert_eq!(RAIL_ENDS[6], [[0, 0, 1], [1, 0, 0]]);
        assert_eq!(RAIL_ENDS[7], [[0, 0, 1], [-1, 0, 0]]);
        assert_eq!(RAIL_ENDS[8], [[0, 0, -1], [-1, 0, 0]]);
        assert_eq!(RAIL_ENDS[9], [[0, 0, -1], [1, 0, 0]]);
        // 모양 읽기: 보통 레일은 meta 0..9, 동력·감지·작동은 아래 3비트 (bit 8 = 켜짐)
        assert_eq!(rail_shape((66 << 4) | 9), 9);
        assert_eq!(rail_shape((27 << 4) | 8), 0);
        assert_eq!(rail_shape((157 << 4) | 8 | 2), 2);
    }

    /// agc.l: 켜진 감지 레일 위 상자 수레 채움 → xi.b, 명령 블록 수레가 먼저 (SuccessCount), 꺼져 있으면 0
    #[test]
    fn detector_rail_comparator_reads_cart() {
        let mut srv = crate::server::test_server("detcmp", 2);
        crate::tick::set_block_quiet(&mut srv, 0, 4, 0, (28 << 4) | 8);
        let mut c = Cart::new(901, CartKind::Chest, 0.5, 4.0, 0.5);
        c.items[0] = Some(Item::new(1, 64, 0));
        c.items[1] = Some(Item::new(368, 8, 0));
        crate::vehicle::with(|v| v.carts.push(c));
        // (64/64 + 8/16) / 27 × 14 = 0.777… → 0, 하나라도 있으면 +1
        let want = (((1.0f32 + 8.0 / 16.0) / 27.0) * 14.0).floor() as i32 + 1;
        assert_eq!(detector_comparator(&srv, 0, 4, 0), want);
        let mut k = Cart::new(902, CartKind::Command, 0.5, 4.0, 0.5);
        k.nbt_extra.set("SuccessCount", Tag::Int(7));
        crate::vehicle::with(|v| v.carts.push(k));
        assert_eq!(detector_comparator(&srv, 0, 4, 0), 7, "명령 블록 수레가 먼저");
        crate::tick::set_block_quiet(&mut srv, 0, 4, 0, 28 << 4);
        assert_eq!(detector_comparator(&srv, 0, 4, 0), 0, "꺼짐");
        crate::vehicle::with(|v| v.carts.clear());
    }

    /// vd: 스포너 수레도 aed 로 몹을 낸다 (Delay 0, 플레이어 16 칸 안)
    #[test]
    fn spawner_cart_spawns() {
        let mut srv = crate::server::test_server("spawncart", 2);
        let (conn, rx) = crate::conn::Conn::test();
        std::mem::forget(rx);
        let mut p = crate::player::Player::new(1, "a".into(), 1, conn);
        p.joined = true;
        p.x = 3.5;
        p.y = 4.0;
        p.z = 3.5;
        srv.players.push(p);
        let mut c = Cart::new(903, CartKind::Spawner, 0.5, 4.0, 0.5);
        c.nbt_extra.set("EntityId", Tag::Str("Blaze".into()));
        c.nbt_extra.set("Delay", Tag::Short(0));
        crate::vehicle::with(|v| v.carts.push(c));
        let before = srv.mobs.list.len();
        tick(&mut srv);
        let n = srv.mobs.list.iter().filter(|m| m.kind == crate::mob::Kind::Blaze).count();
        assert!(srv.mobs.list.len() > before && n > 0, "블레이즈가 나옴 {n}");
        let d = crate::vehicle::with(|v| v.carts.iter().find(|c| c.eid == 903).map(|c| c.nbt_extra.int("Delay")));
        assert!(d.is_some_and(|d| (200..800).contains(&d)), "새 Delay {d:?}");
        crate::vehicle::with(|v| v.carts.clear());
    }

    #[test]
    fn cart_kinds_items_and_slots() {
        assert_eq!(kind_of_item(328), Some(CartKind::Rideable));
        assert_eq!(kind_of_item(342), Some(CartKind::Chest));
        assert_eq!(kind_of_item(343), Some(CartKind::Furnace));
        assert_eq!(kind_of_item(407), Some(CartKind::Tnt));
        assert_eq!(kind_of_item(408), Some(CartKind::Hopper));
        assert_eq!(kind_of_item(422), Some(CartKind::Command));
        assert_eq!(kind_of_item(333), None);
        assert_eq!(CartKind::Chest.slots(), 27);
        assert_eq!(CartKind::Hopper.slots(), 5);
        assert_eq!(Cart::new(1, CartKind::Furnace, 0.0, 0.0, 0.0).max_speed(), 0.2);
        assert_eq!(Cart::new(1, CartKind::Rideable, 0.0, 0.0, 0.0).max_speed(), 0.4);
    }

    #[test]
    fn insert_cart_stacks_and_leaves_rest() {
        let mut c = Cart::new(1, CartKind::Hopper, 0.0, 0.0, 0.0);
        for _ in 0..4 {
            assert!(insert_cart(&mut c, Item::new(1, 64, 0)).is_none());
        }
        assert!(insert_cart(&mut c, Item::new(1, 6, 0)).is_none());
        assert_eq!(c.items[0].as_ref().unwrap().count, 64);
        assert_eq!(c.items[4].as_ref().unwrap().count, 6);
        // 남은 자리 58칸(5번 칸) → 같은 종류 100개 중 42개가 남는다
        let left = insert_cart(&mut c, Item::new(1, 100, 0)).unwrap();
        assert_eq!(left.count, 42);
    }

    #[test]
    fn save_ids_and_degrees() {
        for k in [CartKind::Rideable, CartKind::Chest, CartKind::Furnace, CartKind::Tnt, CartKind::Spawner, CartKind::Hopper, CartKind::Command] {
            assert!(is_save_id(k.save_id()));
        }
        assert!(is_save_id("Minecart"));
        assert!(!is_save_id("Boat"));
        assert_eq!(wrap_degrees(350.0), -10.0);
        assert_eq!(wrap_degrees(-350.0), 10.0);
    }
}
