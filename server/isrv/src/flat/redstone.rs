//! ---- bug1165 ---- 1.16.5 모드 확장 블록(1.13~1.16 새 블록)의 레드스톤 (shino 제보 7: 새 레드스톤 계열이 하나도 안 움직임).
//! 1.8 엔진(redstone_power·redstone·redstone_sensor·redstone_diode·piston)은 1.8 번호만 알아서, 확장 번호의 단추·압력판·다락문·문·
//! 울타리 문·과녁·종·퇴비통·벌집·리스폰 정박기가 신호를 안 내고, 안 받고, 손으로도 안 열렸다. 여기서 정품 1.16.5 규칙을 옮겨
//! 엔진 갈래 몇 줄(`redstone_power`·`tick/update`·`tick/mod`·`redstone_sensor`·`redstone_diode`·`flat/work`·`bow`)로 잇는다.
//!
//! 정품 1.16.5 대조 (난독 → 공식): buv ButtonBlock (cbx WoodButtonBlock 30틱 · cao StoneButtonBlock 20틱 — 화살 누르기는 안 옮김, 미확인) ·
//! buf BasePressurePlateBlock + byy PressurePlateBlock (EVERYTHING 나무 · MOBS 윤나는 흑암석, 20틱 다시 보기) ·
//! cbb TrapDoorBlock · bwb DoorBlock · bwr FenceGateBlock (use·neighborChanged, 레벨 사건 1005~1014) ·
//! cay TargetBlock (맞은 점 → 세기, 화살 20틱 · 그 밖 8틱) · bum BellBlock.neighborChanged (켜지는 순간 울림) ·
//! bvk ComposterBlock·buk BeehiveBlock·bzj RespawnAnchorBlock getAnalogOutputSignal · bic.a 용기 채움(훈연기·용광로).
//! 방향 약속: isrv `side` = 신호 내는 블록 → 받는 블록 쪽 (정품 getDirectSignal 의 dir 반대).

use super::Blk;
use crate::redstone_power as rp;
use crate::server::Server;
use crate::tick;

type Pos = (i32, i32, i32);

/// 레드스톤 쪽에서 보는 확장 블록 갈래
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    /// 단추 (나무면 true)
    Button(bool),
    /// 압력판 (나무 = EVERYTHING 이면 true)
    Plate(bool),
    Trapdoor,
    Door,
    Gate,
    Target,
    Bell,
    /// 비교기 값만 내는 것
    Analog,
    /// ---- blk1165 ---- bxy 독서대: 쪽 넘길 때 2틱 powered (사방 약 15 · 아래 칸 강 15) + 비교기 cdb.j
    Lectern,
}

/// 이름 → 갈래
pub fn kind_of_name(n: &str) -> Option<Kind> {
    Some(if n.ends_with("_button") {
        Kind::Button(n != "polished_blackstone_button")
    } else if n.ends_with("_pressure_plate") {
        Kind::Plate(n != "polished_blackstone_pressure_plate")
    } else if n.ends_with("_trapdoor") {
        Kind::Trapdoor
    } else if n.ends_with("_door") {
        Kind::Door
    } else if n.ends_with("_fence_gate") {
        Kind::Gate
    } else {
        match n {
            "target" => Kind::Target,
            "bell" => Kind::Bell,
            "composter" | "beehive" | "bee_nest" | "respawn_anchor" | "smoker" | "blast_furnace" | "barrel" => Kind::Analog,
            "lectern" => Kind::Lectern,
            _ => return None,
        }
    })
}

fn ext(raw: u16) -> Option<(&'static Blk, usize, Kind)> {
    if !super::on() {
        return None;
    }
    let (b, i) = super::ext(raw)?;
    Some((b, i, kind_of_name(b.local())?))
}

fn yes(b: &Blk, i: usize, p: &str) -> bool {
    b.get(i, p) == Some("true")
}

fn tf(v: bool) -> &'static str {
    if v {
        "true"
    } else {
        "false"
    }
}

/// 방향 이름 → isrv cq 번호 (0 아래 1 위 2 북 3 남 4 서 5 동)
fn dir_num(d: &str) -> u8 {
    match d {
        "down" => 0,
        "up" => 1,
        "north" => 2,
        "south" => 3,
        "west" => 4,
        _ => 5,
    }
}

/// FaceAttachedHorizontalDirectionalBlock.getConnectedDirection: 천장 → 아래, 바닥 → 위, 벽 → facing (단추에서 붙은 블록 반대쪽)
fn connected_dir(b: &Blk, i: usize) -> u8 {
    match b.get(i, "face") {
        Some("ceiling") => 0,
        Some("floor") => 1,
        _ => dir_num(b.get(i, "facing").unwrap_or("north")),
    }
}

/// 신호를 내는가 (isSignalSource) — `id` 는 raw>>4 (확장 블록은 id 여럿에 걸침)
pub fn is_source_id(id: u16) -> bool {
    ext(id << 4).is_some_and(|(_, _, k)| matches!(k, Kind::Button(_) | Kind::Plate(_) | Kind::Target | Kind::Lectern))
}

/// getSignal (약한 신호) — 단추·압력판은 켜지면 사방 15, 과녁은 power
pub fn weak(raw: u16, _side: u8) -> Option<i32> {
    let (b, i, k) = ext(raw)?;
    Some(match k {
        Kind::Button(_) | Kind::Plate(_) | Kind::Lectern => {
            if yes(b, i, "powered") {
                15
            } else {
                0
            }
        }
        Kind::Target => b.get(i, "power").and_then(|v| v.parse().ok()).unwrap_or(0),
        _ => 0,
    })
}

/// getDirectSignal (강한 신호) — 단추: 붙은 블록 쪽만 · 압력판: 아래 칸만 · 과녁: 없음(buo 기본 0)
pub fn strong(raw: u16, side: u8) -> Option<i32> {
    let (b, i, k) = ext(raw)?;
    Some(match k {
        Kind::Button(_) if yes(b, i, "powered") && side == rp::opposite(connected_dir(b, i)) => 15,
        Kind::Plate(_) if yes(b, i, "powered") && side == 0 => 15,
        // bxy.b(ceh, brc, fx, gc) getDirectSignal: dir == UP (받는 쪽이 아래 칸) 이면 15
        Kind::Lectern if yes(b, i, "powered") && side == 0 => 15,
        _ => 0,
    })
}

/// hasAnalogOutputSignal
pub fn has_analog(id: u16) -> bool {
    ext(id << 4).is_some_and(|(_, _, k)| matches!(k, Kind::Analog | Kind::Lectern))
}

/// getAnalogOutputSignal
pub fn analog(srv: &Server, x: i32, y: i32, z: i32) -> i32 {
    let Some((b, i, _)) = ext(srv.world.get(x, y, z)) else { return 0 };
    let num = |p: &str| b.get(i, p).and_then(|v| v.parse::<i32>().ok()).unwrap_or(0);
    match b.local() {
        // bvk: level 0..8
        "composter" => num("level"),
        // buk: honey_level 0..5
        "beehive" | "bee_nest" => num("honey_level"),
        // bzj.a(ceh, 15): floor((charges − 0) / 4 × 15)
        "respawn_anchor" => ((num("charges") as f32) / 4.0 * 15.0).floor() as i32,
        // bic.a(ccj) getRedstoneSignalFromBlockEntity (AbstractFurnaceBlock)
        "smoker" | "blast_furnace" => crate::redstone_diode::container_signal(srv, x, y, z),
        // ---- blk1165 ---- btx 통 bic.a(ccj) · bxy 독서대 (책 있으면 cdb.j)
        "barrel" => crate::redstone_diode::container_signal(srv, x, y, z),
        "lectern" => super::use16::lectern_signal(srv, (x, y, z)),
        _ => 0,
    }
}

fn level_event(srv: &Server, p: Pos, event: i32) {
    let mut o = crate::proto::Out::id(0x28);
    o.i32(event).pos(p.0, p.1, p.2).i32(0).bool(false);
    srv.broadcast(o);
}

fn sound(srv: &Server, p: Pos, name: &str, vol: f32, pitch: f32) {
    crate::mob::sound(srv, name, p.0 as f64 + 0.5, p.1 as f64 + 0.5, p.2 as f64 + 0.5, vol, pitch);
}

/// 단추 소리 (buv.a(bfw, bry, fx, boolean): 0.3, 켜짐 0.6 · 꺼짐 0.5)
fn button_sound(srv: &Server, p: Pos, wood: bool, on: bool) {
    let n = match (wood, on) {
        (true, true) => "block.wooden_button.click_on",
        (true, false) => "block.wooden_button.click_off",
        (false, true) => "block.stone_button.click_on",
        (false, false) => "block.stone_button.click_off",
    };
    sound(srv, p, n, 0.3, if on { 0.6 } else { 0.5 });
}

/// 단추 updateNeighbours: 자기 칸 + 붙은 블록 칸에 알림 (자기 칸은 set_block 이 이미 알렸다)
fn button_notify(srv: &mut Server, p: Pos, b: &Blk, i: usize) {
    let (dx, dy, dz) = rp::offset(rp::opposite(connected_dir(b, i)));
    tick::notify_block(srv, p.0 + dx, p.1 + dy, p.2 + dz);
}

/// 누르기 (Block.use). Some(true) = 처리함
pub fn activate(srv: &mut Server, i: usize, x: i32, y: i32, z: i32) -> Option<bool> {
    let raw = srv.world.get(x, y, z);
    let (b, k, kind) = ext(raw)?;
    let p = (x, y, z);
    match kind {
        // buv.use: 켜져 있으면 CONSUME, 아니면 press (powered, 알림, 예약 틱 30/20) + 소리
        Kind::Button(wood) => {
            if !yes(b, k, "powered") {
                tick::set_block(srv, x, y, z, b.raw(b.with(k, "powered", "true")));
                button_notify(srv, p, b, k);
                tick::schedule(srv, x, y, z, b.id, if wood { 30 } else { 20 });
                button_sound(srv, p, wood, true);
            }
            Some(true)
        }
        // cbb.use: 쇠 아니면 open 뒤집기 (flag 2) · 소리 1007 열림 / 1013 닫힘
        Kind::Trapdoor => {
            let open = !yes(b, k, "open");
            tick::set_block(srv, x, y, z, b.raw(b.with(k, "open", tf(open))));
            level_event(srv, p, if open { 1007 } else { 1013 });
            Some(true)
        }
        // bwb.use: open 뒤집기 (flag 10, 다른 반쪽도 updateShape 로 따라감) · 1006 열림 / 1012 닫힘
        Kind::Door => {
            let open = !yes(b, k, "open");
            set_door(srv, p, b, k, Some(open), None);
            level_event(srv, p, if open { 1006 } else { 1012 });
            Some(true)
        }
        // bwr.use: 열려 있으면 닫기, 닫혀 있으면 (facing 이 플레이어 방향 반대면 플레이어 방향으로) 열기 · 1008 / 1014
        Kind::Gate => {
            let k2 = if yes(b, k, "open") {
                b.with(k, "open", "false")
            } else {
                let pd = ["south", "west", "north", "east"][((srv.players[i].yaw * 4.0 / 360.0 + 0.5).floor() as i32 & 3) as usize];
                let opp = match pd {
                    "south" => "north",
                    "north" => "south",
                    "west" => "east",
                    _ => "west",
                };
                let kk = if b.get(k, "facing") == Some(opp) { b.with(k, "facing", pd) } else { k };
                b.with(kk, "open", "true")
            };
            tick::set_block(srv, x, y, z, b.raw(k2));
            level_event(srv, p, if yes(b, k2, "open") { 1008 } else { 1014 });
            Some(true)
        }
        _ => None,
    }
}

/// 문 두 반쪽을 같이 (DoorBlock.updateShape 가 다른 반쪽의 facing·open·hinge·powered 를 따라가게 한다)
fn set_door(srv: &mut Server, p: Pos, b: &Blk, k: usize, open: Option<bool>, powered: Option<bool>) {
    let set = |k: usize| {
        let mut k = k;
        if let Some(o) = open {
            k = b.with(k, "open", tf(o));
        }
        if let Some(w) = powered {
            k = b.with(k, "powered", tf(w));
        }
        k
    };
    let other_y = if b.get(k, "half") == Some("lower") { p.1 + 1 } else { p.1 - 1 };
    let other = srv.world.get(p.0, other_y, p.2);
    if let Some((b2, k2)) = super::ext(other) {
        if std::ptr::eq(b2, b) && b2.get(k2, "half") != b.get(k, "half") {
            let n2 = b.raw(set(k2));
            if n2 != other {
                tick::set_block(srv, p.0, other_y, p.2, n2);
            }
        }
    }
    tick::set_block(srv, p.0, p.1, p.2, b.raw(set(k)));
}

/// neighborChanged (tick/update.rs neighbor_changed 에서): 다락문·문·울타리 문·종
pub fn neighbor(srv: &mut Server, x: i32, y: i32, z: i32) {
    let raw = srv.world.get(x, y, z);
    let Some((b, k, kind)) = ext(raw) else { return };
    let p = (x, y, z);
    match kind {
        // cbb.neighborChanged: 신호 ≠ powered 면 (open ≠ 신호면 open 바꾸고 소리) powered 바꿈 (flag 2)
        Kind::Trapdoor => {
            let sig = rp::is_block_powered(srv, x, y, z);
            if sig != yes(b, k, "powered") {
                let mut k2 = k;
                if yes(b, k, "open") != sig {
                    k2 = b.with(k2, "open", tf(sig));
                    level_event(srv, p, if sig { 1007 } else { 1013 });
                }
                k2 = b.with(k2, "powered", tf(sig));
                tick::set_block(srv, x, y, z, b.raw(k2));
            }
        }
        // bwb.neighborChanged: 이 칸 또는 다른 반쪽 칸에 신호 — powered 와 다르면 (open 과 다르면 소리) open·powered = 신호
        Kind::Door => {
            let other_y = if b.get(k, "half") == Some("lower") { y + 1 } else { y - 1 };
            let sig = rp::is_block_powered(srv, x, y, z) || rp::is_block_powered(srv, x, other_y, z);
            if sig != yes(b, k, "powered") {
                if sig != yes(b, k, "open") {
                    level_event(srv, p, if sig { 1006 } else { 1012 });
                }
                set_door(srv, p, b, k, Some(sig), Some(sig));
            }
        }
        // bwr.neighborChanged: powered 와 다르면 open·powered = 신호 (flag 2), open 이 바뀌었으면 소리
        Kind::Gate => {
            let sig = rp::is_block_powered(srv, x, y, z);
            if yes(b, k, "powered") != sig {
                let k2 = b.with(b.with(k, "powered", tf(sig)), "open", tf(sig));
                tick::set_block(srv, x, y, z, b.raw(k2));
                if yes(b, k, "open") != sig {
                    level_event(srv, p, if sig { 1008 } else { 1014 });
                }
            }
        }
        // bum.neighborChanged: 신호 ≠ powered 면 (켜지는 순간 attemptToRing) powered 바꿈 (flag 3)
        Kind::Bell => {
            let sig = rp::is_block_powered(srv, x, y, z);
            if sig != yes(b, k, "powered") {
                if sig {
                    crate::mob::raid::ring(srv, None, p);
                }
                let now = srv.world.get(x, y, z);
                if let Some((b2, k2)) = super::ext(now) {
                    tick::set_block(srv, x, y, z, b2.raw(b2.with(k2, "powered", tf(sig))));
                }
            }
        }
        _ => {}
    }
}

/// 놓을 때 (getStateForPlacement): 다락문·울타리 문은 신호면 open·powered, 문은 이 칸·위 칸 신호면 open·powered
pub fn placed(srv: &mut Server, x: i32, y: i32, z: i32) {
    let raw = srv.world.get(x, y, z);
    let Some((b, k, kind)) = ext(raw) else { return };
    let sig = match kind {
        Kind::Trapdoor | Kind::Gate => rp::is_block_powered(srv, x, y, z),
        Kind::Door if b.get(k, "half") == Some("lower") => rp::is_block_powered(srv, x, y, z) || rp::is_block_powered(srv, x, y + 1, z),
        _ => return,
    };
    if sig {
        if kind == Kind::Door {
            set_door(srv, (x, y, z), b, k, Some(true), Some(true));
        } else {
            tick::set_block(srv, x, y, z, b.raw(b.with(b.with(k, "open", "true"), "powered", "true")));
        }
    }
}

/// 예약 틱 (tick/mod.rs): 단추 놓기 · 압력판 다시 보기 · 과녁 끄기
pub fn scheduled(srv: &mut Server, x: i32, y: i32, z: i32) {
    let raw = srv.world.get(x, y, z);
    // ---- blk1165 ---- 레드스톤 아닌 새 블록 (대나무·덩굴 받침 tick) 은 use16 으로
    let Some((b, k, kind)) = ext(raw) else { return super::use16::scheduled(srv, (x, y, z)) };
    let p = (x, y, z);
    match kind {
        // buv.tick: 켜져 있으면 (나무는 화살 검사 — 안 옮김) powered=false, 알림, 꺼짐 소리
        Kind::Button(wood) => {
            if yes(b, k, "powered") {
                tick::set_block(srv, x, y, z, b.raw(b.with(k, "powered", "false")));
                button_notify(srv, p, b, k);
                button_sound(srv, p, wood, false);
            }
        }
        // buf.tick: 켜져 있으면 checkPressed
        Kind::Plate(_) => {
            if yes(b, k, "powered") {
                plate_check(srv, x, y, z);
            }
        }
        // ---- blk1165 ---- bxy.a(ceh, aag, fx, Random) tick: powered=false + 아래 칸 알림
        Kind::Lectern => super::use16::lectern_unpower(srv, p),
        // cay.tick: power ≠ 0 이면 0 (flag 3)
        Kind::Target => {
            if b.get(k, "power") != Some("0") {
                tick::set_block(srv, x, y, z, b.raw(b.with(k, "power", "0")));
            }
        }
        // ---- blk1165 ---- 퇴비통 7→8 (bvk.tick) · 통 다시 보기 (ccc.h) — flat::use16
        _ => super::use16::scheduled(srv, p),
    }
}

/// 압력판이 엔티티 충돌 후보 칸인가 (redstone_sensor::tick — 정품 entityInside 대신 틱마다 훑는다)
pub fn is_plate(raw: u16) -> bool {
    ext(raw).is_some_and(|(_, _, k)| matches!(k, Kind::Plate(_)))
}

/// 엔티티가 올라옴 (buf.entityInside: 꺼져 있으면 checkPressed) — 켜져 있으면 예약 틱이 다시 본다
pub fn plate_touch(srv: &mut Server, x: i32, y: i32, z: i32) {
    let raw = srv.world.get(x, y, z);
    let Some((b, k, Kind::Plate(_))) = ext(raw) else { return };
    if !yes(b, k, "powered") {
        plate_check(srv, x, y, z);
    }
}

/// buf.checkPressed + byy.getSignalStrength: 위 상자(0.125..0.875, 0..0.25) 안에 나무 = 모든 엔티티 · 흑암석 = 살아 있는 것
fn plate_check(srv: &mut Server, x: i32, y: i32, z: i32) {
    let raw = srv.world.get(x, y, z);
    let Some((b, k, Kind::Plate(wood))) = ext(raw) else { return };
    let was = yes(b, k, "powered");
    let now = crate::redstone_sensor::plate_occupied(srv, x, y, z, !wood);
    let p = (x, y, z);
    if was != now {
        // flag 2 + updateNeighbours (자기 칸 + 아래 칸)
        tick::set_block(srv, x, y, z, b.raw(b.with(k, "powered", tf(now))));
        tick::notify_block(srv, x, y - 1, z);
    }
    // byy.playOn/Off: 나무 0.3, 0.8 / 0.7 · 돌 0.3, 0.6 / 0.5
    if !was && now {
        sound(srv, p, if wood { "block.wooden_pressure_plate.click_on" } else { "block.stone_pressure_plate.click_on" }, 0.3, if wood { 0.8 } else { 0.6 });
    } else if was && !now {
        sound(srv, p, if wood { "block.wooden_pressure_plate.click_off" } else { "block.stone_pressure_plate.click_off" }, 0.3, if wood { 0.7 } else { 0.5 });
    }
    if now {
        tick::schedule(srv, x, y, z, b.id, 20);
    }
}

/// cay.onProjectileHit: 맞은 점 `q` (세계 좌표) → 세기, 화살 20틱 · 그 밖 8틱 동안 (이미 예약돼 있으면 세기만 안 바꿈)
pub fn target_hit(srv: &mut Server, p: Pos, q: (f64, f64, f64), arrow: bool) {
    let raw = srv.world.get(p.0, p.1, p.2);
    let Some((b, k, Kind::Target)) = ext(raw) else { return };
    let power = target_power(p, q);
    if tick::pending_in(p.0, p.0, p.2, p.2).iter().any(|e| e.3 == p.1 && e.5 == b.id) {
        return;
    }
    tick::set_block(srv, p.0, p.1, p.2, b.raw(b.with(k, "power", &power.to_string())));
    tick::schedule(srv, p.0, p.1, p.2, b.id, if arrow { 20 } else { 8 });
}

/// cay.a(dcj, dcn): 맞은 면 축을 뺀 두 축에서 가운데로부터 먼 쪽 → max(1, ceil(15 × clamp((0.5 − d) / 0.5)))
pub fn target_power(p: Pos, q: (f64, f64, f64)) -> i32 {
    // 맞은 면: 칸 경계에 가장 가까운 축 (블록 칸 기준)
    let edge = |v: f64, lo: i32| (v - lo as f64).abs().min((v - (lo + 1) as f64).abs());
    let ex = edge(q.0, p.0);
    let ey = edge(q.1, p.1);
    let ez = edge(q.2, p.2);
    // 정품은 frac(맞은 점) − 0.5 — 경계 값 1.0 의 frac 은 0 이라 같은 거리가 되므로 칸 기준 거리로 대신
    let ax = (q.0 - p.0 as f64 - 0.5).abs();
    let ay = (q.1 - p.1 as f64 - 0.5).abs();
    let az = (q.2 - p.2 as f64 - 0.5).abs();
    let d = if ey <= ex && ey <= ez {
        ax.max(az)
    } else if ex <= ez {
        ay.max(az)
    } else {
        ax.max(ay)
    };
    let v = 15.0 * ((0.5 - d) / 0.5).clamp(0.0, 1.0);
    (v.ceil() as i32).max(1)
}

/// 피스톤: 끈끈한가 (cee.a(buo): 슬라임·꿀)
pub fn sticky(raw: u16) -> bool {
    raw >> 4 == 165 || is_honey(raw)
}

pub fn is_honey(raw: u16) -> bool {
    super::on() && super::ext(raw).is_some_and(|(b, _)| b.local() == "honey_block")
}

/// cee.a(buo, buo) canStickToEachOther: 꿀·슬라임끼리는 안 붙음, 그 밖은 하나라도 끈끈하면
pub fn can_stick(a: u16, b: u16) -> bool {
    let (ha, hb) = (is_honey(a), is_honey(b));
    let (sa, sb) = (a >> 4 == 165, b >> 4 == 165);
    if (ha && sb) || (sa && hb) {
        return false;
    }
    sticky(a) || sticky(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 과녁_세기() {
        // 위면 가운데 → 15, 모서리 → 1
        assert_eq!(target_power((0, 0, 0), (0.5, 1.0, 0.5)), 15);
        assert_eq!(target_power((0, 0, 0), (0.999, 1.0, 0.999)), 1);
        // 북면(z=0) 가운데에서 x 로 0.25 → ceil(15 × 0.5) = 8
        assert_eq!(target_power((0, 0, 0), (0.75, 0.5, 0.0)), 8);
    }

    #[test]
    fn 갈래() {
        assert_eq!(kind_of_name("spruce_button"), Some(Kind::Button(true)));
        assert_eq!(kind_of_name("polished_blackstone_button"), Some(Kind::Button(false)));
        assert_eq!(kind_of_name("polished_blackstone_pressure_plate"), Some(Kind::Plate(false)));
        assert_eq!(kind_of_name("crimson_door"), Some(Kind::Door));
        assert_eq!(kind_of_name("warped_trapdoor"), Some(Kind::Trapdoor));
        assert_eq!(kind_of_name("soul_torch"), None);
        assert_eq!(kind_of_name("lantern"), None);
    }

    // ── 엔진 연결 시험 (평지 시험 서버, 1.16.5 모드) ──

    fn raw(name: &str, props: &[(&str, &str)]) -> u16 {
        let p: Vec<(String, String)> = props.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        crate::flat::up(crate::flat::state_of(&format!("minecraft:{name}"), &p).unwrap())
    }

    fn run_ticks(srv: &mut Server, n: u32) {
        for _ in 0..n {
            srv.tick += 1;
            srv.world.time += 1;
            crate::tick::world_tick(srv);
        }
    }

    fn with16<T>(f: impl FnOnce() -> T) -> T {
        crate::ver::set_current(crate::ver::SrvVer::V1_16_5);
        let r = f();
        crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
        r
    }

    fn name_at(srv: &Server, x: i32, y: i32, z: i32) -> String {
        let r = srv.world.get(x, y, z);
        match super::super::ext(r) {
            Some((b, i)) => format!("{}#{}", b.local(), i),
            None => format!("{}:{}", r >> 4, r & 15),
        }
    }

    /// cee: 꿀 블록은 위 돌을 끌고 가지만 옆 슬라임은 안 끌고, 슬라임은 옆 꿀을 안 끈다
    #[test]
    fn 꿀_슬라임_피스톤() {
        with16(|| {
            let mut srv = crate::server::test_server("red16-honey", 1);
            let honey = raw("honey_block", &[]);
            let y = 10;
            // 피스톤 1: 꿀 + 위 돌 + 옆 슬라임
            srv.world.set(0, y, 0, (29 << 4) | 2); // 끈끈이 피스톤, 북(2)
            srv.world.set(0, y, -1, honey);
            srv.world.set(0, y + 1, -1, 1 << 4);
            srv.world.set(-1, y, -1, 165 << 4);
            // 피스톤 2: 슬라임 + 위 돌 + 옆 꿀
            srv.world.set(6, y, 0, (29 << 4) | 2);
            srv.world.set(6, y, -1, 165 << 4);
            srv.world.set(6, y + 1, -1, 1 << 4);
            srv.world.set(5, y, -1, honey);
            crate::tick::set_block(&mut srv, 0, y, 1, 152 << 4);
            crate::tick::set_block(&mut srv, 6, y, 1, 152 << 4);
            run_ticks(&mut srv, 6);
            assert_eq!(srv.world.get(0, y, -2), honey, "꿀이 밀림");
            assert_eq!(srv.world.get(0, y + 1, -2) >> 4, 1, "꿀 위 돌이 따라감");
            assert_eq!(srv.world.get(-1, y, -1) >> 4, 165, "꿀 옆 슬라임은 남음");
            assert_eq!(srv.world.get(6, y, -2) >> 4, 165, "슬라임이 밀림");
            assert_eq!(srv.world.get(6, y + 1, -2) >> 4, 1, "슬라임 위 돌이 따라감");
            assert_eq!(srv.world.get(5, y, -1), honey, "슬라임 옆 꿀은 남음: {}", name_at(&srv, 5, y, -2));
        });
    }

    /// cbb·bwb·bwr·bum neighborChanged: 레드스톤 블록을 두면 다락문·문(두 반쪽)·울타리 문 열림, 종 powered
    #[test]
    fn 신호_받기() {
        with16(|| {
            let mut srv = crate::server::test_server("red16-recv", 1);
            let y = 10;
            srv.world.set(0, y, 0, raw("crimson_trapdoor", &[("half", "bottom"), ("facing", "south")]));
            srv.world.set(3, y, 0, raw("warped_door", &[("half", "lower"), ("facing", "south")]));
            srv.world.set(3, y + 1, 0, raw("warped_door", &[("half", "upper"), ("facing", "south")]));
            srv.world.set(6, y, 0, raw("crimson_fence_gate", &[("facing", "south")]));
            srv.world.set(9, y, 0, raw("bell", &[("attachment", "floor"), ("facing", "south")]));
            for x in [0, 3, 6, 9] {
                crate::tick::set_block(&mut srv, x, y, -1, 152 << 4);
            }
            run_ticks(&mut srv, 2);
            for (x, yy) in [(0, y), (3, y), (3, y + 1), (6, y)] {
                let (b, i) = super::super::ext(srv.world.get(x, yy, 0)).unwrap();
                assert_eq!(b.get(i, "open"), Some("true"), "{} 열림", b.local());
                assert_eq!(b.get(i, "powered"), Some("true"), "{} powered", b.local());
            }
            let (b, i) = super::super::ext(srv.world.get(9, y, 0)).unwrap();
            assert_eq!(b.get(i, "powered"), Some("true"));
            for x in [0, 3, 6, 9] {
                crate::tick::set_block(&mut srv, x, y, -1, 0);
            }
            run_ticks(&mut srv, 2);
            for (x, yy) in [(0, y), (3, y), (3, y + 1), (6, y)] {
                let (b, i) = super::super::ext(srv.world.get(x, yy, 0)).unwrap();
                assert_eq!(b.get(i, "open"), Some("false"), "{} 닫힘", b.local());
            }
        });
    }

    /// buv: 나무 단추 30틱 · 흑암 단추 20틱 동안 붙은 램프가 켜짐. 영혼 횃불은 신호가 아님
    #[test]
    fn 단추_램프() {
        with16(|| {
            let mut srv = crate::server::test_server("red16-btn", 1);
            let y = 10;
            for (x, n) in [(0, "spruce_button"), (3, "polished_blackstone_button")] {
                srv.world.set(x, y, -1, 123 << 4);
                srv.world.set(x, y, 0, raw(n, &[("face", "wall"), ("facing", "south")]));
            }
            srv.world.set(6, y, -1, 123 << 4);
            crate::tick::set_block(&mut srv, 6, y, 0, raw("soul_torch", &[]));
            assert_eq!(activate(&mut srv, 0, 0, y, 0), Some(true));
            assert_eq!(activate(&mut srv, 0, 3, y, 0), Some(true));
            run_ticks(&mut srv, 2);
            assert_eq!(srv.world.get(0, y, -1) >> 4, 124, "나무 단추 램프 켜짐");
            assert_eq!(srv.world.get(3, y, -1) >> 4, 124, "흑암 단추 램프 켜짐");
            assert_eq!(srv.world.get(6, y, -1) >> 4, 123, "영혼 횃불은 신호 아님");
            run_ticks(&mut srv, 20);
            assert_eq!(srv.world.get(0, y, -1) >> 4, 124, "나무 단추는 아직");
            assert!(!yes(super::super::ext(srv.world.get(3, y, 0)).unwrap().0, super::super::ext(srv.world.get(3, y, 0)).unwrap().1, "powered"), "흑암 단추 20틱에 꺼짐");
            run_ticks(&mut srv, 15);
            assert!(!yes(super::super::ext(srv.world.get(0, y, 0)).unwrap().0, super::super::ext(srv.world.get(0, y, 0)).unwrap().1, "powered"), "나무 단추 30틱에 꺼짐");
        });
    }

    /// bvk·buk·bzj getAnalogOutputSignal → 비교기 → 가루 세기. 옆에 레드스톤 블록이면 비교 모드 출력 0 (bvy.getAlternateSignal 15)
    #[test]
    fn 비교기_새_블록() {
        with16(|| {
            let mut srv = crate::server::test_server("red16-cmp", 1);
            let y = 4;
            for (x, r) in [
                (0, raw("composter", &[("level", "5")])),
                (3, raw("beehive", &[("honey_level", "3"), ("facing", "south")])),
                (6, raw("respawn_anchor", &[("charges", "2")])),
            ] {
                srv.world.set(x, y, -1, r);
                // 비교기 (1.8 꼴: 149 meta 2 = 북향 — 입력 북쪽, 출력 남쪽)
                crate::tick::set_block(&mut srv, x, y, 0, (149 << 4) | 2);
                crate::tick::set_block(&mut srv, x, y, 1, 55 << 4);
            }
            run_ticks(&mut srv, 6);
            assert_eq!(srv.world.get(0, y, 1) & 15, 5, "퇴비통 5");
            assert_eq!(srv.world.get(3, y, 1) & 15, 3, "벌집 3");
            assert_eq!(srv.world.get(6, y, 1) & 15, 7, "정박기 floor(2/4·15)=7");
            crate::tick::set_block(&mut srv, 1, y, 0, 152 << 4);
            run_ticks(&mut srv, 6);
            assert_eq!(srv.world.get(0, y, 1) & 15, 0, "옆 레드스톤 블록 15 > 5 → 0");
        });
    }

    /// btx 통(27칸 채움 0..15) · bxy 독서대(책 없음 0, 책 쪽 비율 1..15) 비교기 신호
    #[test]
    fn 비교기_통과_독서대() {
        with16(|| {
            let mut srv = crate::server::test_server("red16-barrel-lectern", 1);
            let y = 4;

            // ── Barrel (27-slot container) ──
            let bp = (0, y, -1);
            srv.world.set(bp.0, bp.1, bp.2, raw("barrel", &[("facing", "up"), ("open", "false")]));
            crate::tick::set_block(&mut srv, 0, y, 0, (149 << 4) | 2);
            crate::tick::set_block(&mut srv, 0, y, 1, 55 << 4);
            run_ticks(&mut srv, 6);
            assert_eq!(analog(&srv, bp.0, bp.1, bp.2), 0, "빈 통 0");
            assert_eq!(srv.world.get(0, y, 1) & 15, 0, "빈 통 비교기 출력 0");

            // 1 item -> signal 1
            crate::container::tiles::ensure(&srv, bp);
            crate::container::tiles::set(bp, 0, Some(crate::proto::Item::new(1, 1, 0)));
            run_ticks(&mut srv, 6);
            assert_eq!(analog(&srv, bp.0, bp.1, bp.2), 1, "통 아이템 1개 → 1");
            assert_eq!(srv.world.get(0, y, 1) & 15, 1, "통 비교기 출력 1");

            // 14 full stacks of 64 out of 27 -> floor(14/27 * 14) + 1 = 8
            for s in 0..14 {
                crate::container::tiles::set(bp, s, Some(crate::proto::Item::new(1, 64, 0)));
            }
            run_ticks(&mut srv, 6);
            assert_eq!(analog(&srv, bp.0, bp.1, bp.2), 8, "통 14스택 → 8");
            assert_eq!(srv.world.get(0, y, 1) & 15, 8, "통 14스택 비교기 출력 8");

            // All 27 slots full -> signal 15
            for s in 0..27 {
                crate::container::tiles::set(bp, s, Some(crate::proto::Item::new(1, 64, 0)));
            }
            run_ticks(&mut srv, 6);
            assert_eq!(analog(&srv, bp.0, bp.1, bp.2), 15, "가득 찬 통 → 15");
            assert_eq!(srv.world.get(0, y, 1) & 15, 15, "가득 찬 통 비교기 출력 15");

            // ── Lectern (book page ratio 1..15, empty 0) ──
            let lp = (4, y, -1);
            srv.world.set(lp.0, lp.1, lp.2, raw("lectern", &[("facing", "south"), ("has_book", "false"), ("powered", "false")]));
            crate::tick::set_block(&mut srv, 4, y, 0, (149 << 4) | 2);
            crate::tick::set_block(&mut srv, 4, y, 1, 55 << 4);
            run_ticks(&mut srv, 6);
            assert_eq!(analog(&srv, lp.0, lp.1, lp.2), 0, "빈 독서대 0");
            assert_eq!(srv.world.get(4, y, 1) & 15, 0, "빈 독서대 비교기 출력 0");

            // Helper to build a written book (id 387) with `n` pages.
            let make_book = |n: usize| {
                let mut it = crate::proto::Item::new(387, 1, 0);
                let mut tag = crate::nbt::Compound::new();
                let pages = (0..n).map(|k| crate::nbt::Tag::Str(format!("p{k}"))).collect();
                tag.set("pages", crate::nbt::Tag::List(8, pages));
                it.tag = Some(tag);
                it
            };

            // Place 15-page book -> page 0 gives signal 1.
            crate::container::tiles::ensure(&srv, lp);
            crate::container::tiles::with(|t| {
                if let Some(x) = t.map.get_mut(&lp) {
                    x.items[0] = Some(make_book(15));
                    x.page = 0;
                    x.dirty = true;
                }
            });
            srv.world.set(lp.0, lp.1, lp.2, raw("lectern", &[("facing", "south"), ("has_book", "true"), ("powered", "false")]));
            crate::redstone_diode::notify_comparators(&mut srv, lp);
            run_ticks(&mut srv, 6);
            assert_eq!(analog(&srv, lp.0, lp.1, lp.2), 1, "15쪽 책 0쪽 → 1");
            assert_eq!(srv.world.get(4, y, 1) & 15, 1, "독서대 0쪽 비교기 출력 1");

            // Turn to page 7 (middle) -> floor(7/14 * 14) + 1 = 8.
            super::super::use16::lectern_set_page(&mut srv, lp, 7);
            run_ticks(&mut srv, 6);
            assert_eq!(analog(&srv, lp.0, lp.1, lp.2), 8, "15쪽 책 7쪽 → 8");
            assert_eq!(srv.world.get(4, y, 1) & 15, 8, "독서대 7쪽 비교기 출력 8");

            // Turn to page 14 (last) -> 15.
            super::super::use16::lectern_set_page(&mut srv, lp, 14);
            run_ticks(&mut srv, 6);
            assert_eq!(analog(&srv, lp.0, lp.1, lp.2), 15, "15쪽 책 14쪽 → 15");
            assert_eq!(srv.world.get(4, y, 1) & 15, 15, "독서대 14쪽 비교기 출력 15");

            // 1-page book -> 15.
            crate::container::tiles::with(|t| {
                if let Some(x) = t.map.get_mut(&lp) {
                    x.items[0] = Some(make_book(1));
                    x.page = 0;
                }
            });
            assert_eq!(analog(&srv, lp.0, lp.1, lp.2), 15, "1쪽 책 → 15");

            // Take book -> signal returns to 0.
            assert!(super::super::use16::lectern_take(&mut srv, lp).is_some());
            run_ticks(&mut srv, 6);
            assert_eq!(analog(&srv, lp.0, lp.1, lp.2), 0, "책 꺼내면 0");
            assert_eq!(srv.world.get(4, y, 1) & 15, 0, "책 꺼낸 뒤 비교기 출력 0");
        });
    }
}

