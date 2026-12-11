//! ---- isflat ---- 1.16 블록 놓기 (BlockItem.place → Block.getStateForPlacement) — 새 블록·새 아이템, 1.16.5 모드.
//!
//! 두 단계: ① [`placement`] (순수, place.rs 가 부름) = 놓을 칸 고르기·반 블록 합치기·기본 상태의 서버 번호 —
//! 그다음 use_block 의 정품 1.8 검사(바꿀 수 있는 칸·몸 겹침·받침·모험 모드)를 그대로 거친다. ② [`after`] (놓은 뒤) = 속성별 정품 규칙으로
//! 실제 1.16 상태를 정해 `World::set16` (물 잠김·벽 붙이 변형·표지판 종류처럼 1.8 번호로 못 담는 것은 보존 칸).
//!
//! 대조한 정품 1.16.5 getStateForPlacement (공식 이름): RotatedPillarBlock(axis = 누른 면 축) · StairBlock(facing = 바라보는 방향, half = 아래면/커서 y>0.5 → top,
//! waterlogged) · SlabBlock(같은 반 블록을 누르면 double, type top/bottom 규칙 같음) · TrapDoorBlock(옆면이면 facing = 그 면 · half = 커서 y, 위/아래면이면 facing = 반대 방향 ·
//! half = 아랫면 top) · FaceAttachedHorizontalDirectionalBlock(버튼·숫돌: 위면 floor·아랫면 ceiling·옆면 wall) · DoorBlock·FenceGateBlock(facing = 바라보는 방향) ·
//! HorizontalDirectionalBlock 류(용광로·훈연기·석재 절단기·베틀·벌집 …: facing = 바라보는 방향의 반대) · BarrelBlock(가장 가까운 시선 방향의 반대, 6방향) ·
//! DirectionalBlock 기본(누른 면) · LanternBlock(아랫면에 놓으면 hanging) · StandingSignBlock(rotation = (yaw+180)·16/360 반올림) ·
//! StandingAndWallBlockItem(옆면이면 벽 변형: *_wall_torch·*_wall_sign·*_coral_wall_fan) · SimpleWaterloggedBlock(물 원천 칸이면 waterlogged)

use super::{block, table, up, Blk};
use crate::place::Placement;
use crate::server::Server;

const FACES: [&str; 6] = ["down", "up", "north", "south", "west", "east"];

/// 1.8 yaw → 바라보는 가로 방향 이름 (Direction.fromYRot: 0 south 1 west 2 north 3 east)
fn look(yaw: f32) -> &'static str {
    ["south", "west", "north", "east"][((yaw * 4.0 / 360.0 + 0.5).floor() as i32 & 3) as usize]
}

fn opposite(d: &str) -> &'static str {
    match d {
        "north" => "south",
        "south" => "north",
        "west" => "east",
        "east" => "west",
        "up" => "down",
        _ => "up",
    }
}

/// 이 아이템이 놓는 1.16 블록 이름 (확장 아이템만 — flat1165.json 의 block 칸)
fn item_block_name(item: i16) -> Option<&'static str> {
    block_name_of_item(super::item(item as i32)?.id)
}

pub fn item_block_name_pub(item: i16) -> Option<&'static str> {
    item_block_name(item)
}

fn block_name_of_item(id: u16) -> Option<&'static str> {
    use std::sync::OnceLock;
    static M: OnceLock<std::collections::HashMap<u16, String>> = OnceLock::new();
    let m = M.get_or_init(|| {
        let v: serde_json::Value = serde_json::from_str(super::JSON).expect("flat1165.json");
        v["items"].as_array().unwrap().iter().filter(|i| !i["block"].as_str().unwrap_or("").is_empty()).map(|i| (i["id"].as_u64().unwrap() as u16, i["block"].as_str().unwrap().to_string())).collect()
    });
    m.get(&id).map(|s| s.as_str())
}

/// 1.16 블록 이름의 기본 상태
pub fn default_state(name: &str) -> Option<u32> {
    super::state_of(&if name.contains(':') { name.to_string() } else { format!("minecraft:{name}") }, &[])
}

/// ① place.rs `placement` 첫머리: 확장 아이템이면 놓을 상태(기본 상태의 서버 번호). 반 블록 위/아래를 누르면 그 칸을 겹으로
pub fn placement(item: i16, clicked: u16, face: u8, _cursor: (f32, f32, f32)) -> Option<Placement> {
    if !super::on() {
        return None;
    }
    let name = item_block_name(item)?;
    // 반 블록 합치기 (SlabBlock.canBeReplaced: 같은 반 블록 + 아래쪽이면 윗면 / 위쪽이면 아랫면)
    if let (Some(b), Some((cb, ci))) = (block(name), super::ext(clicked)) {
        if std::ptr::eq(b, cb) && b.prop("type").is_some() && b.local().ends_with("_slab") {
            let ty = cb.get(ci, "type").unwrap_or("");
            if (ty == "bottom" && face == 1) || (ty == "top" && face == 0) {
                let i = cb.with(ci, "type", "double");
                return Some(Placement { state: cb.raw(i), extra: None, at_clicked: true });
            }
        }
    }
    let s = default_state(name)?;
    Some(Placement { state: up(s), extra: None, at_clicked: false })
}

pub struct Ctx {
    pub face: u8,
    pub cursor: (f32, f32, f32),
    pub yaw: f32,
    pub pitch: f32,
    /// 놓기 전 그 칸 (물 원천이면 waterlogged)
    pub replaced: u16,
}

/// 정품 getStateForPlacement 규칙 (속성 이름별) → 블록 안 상태 순번
fn rules(b: &Blk, base: usize, c: &Ctx) -> usize {
    let n = b.local();
    let mut i = base;
    let face = FACES[c.face.min(5) as usize];
    let horiz = c.face >= 2;
    let top = c.face == 0 || (c.face != 1 && c.cursor.1 > 0.5);
    if b.prop("axis").is_some() {
        i = b.with(i, "axis", match c.face { 0 | 1 => "y", 2 | 3 => "z", _ => "x" });
    }
    if let Some(k) = b.prop("facing") {
        let six = b.props[k].1.len() == 6;
        let f = if n.ends_with("_stairs") || n.ends_with("_door") || n.ends_with("_fence_gate") {
            look(c.yaw)
        } else if n.ends_with("_trapdoor") {
            if horiz { face } else { opposite(look(c.yaw)) }
        } else if b.prop("face").is_some() {
            if horiz { face } else { look(c.yaw) }
        } else if n.contains("wall_") {
            face
        } else if matches!(n, "campfire" | "soul_campfire") || (n == "bell" && !horiz) {
            // ---- fin1165 ---- CampfireBlock·BellBlock(바닥/천장).getStateForPlacement: facing = 가로 시선 그대로 (전수 대조 #11·#3)
            look(c.yaw)
        } else if n == "barrel" {
            // Direction.orderedByNearest(시선): 위/아래를 많이 보면 그쪽 — 반대
            if c.pitch > 45.0 { "up" } else if c.pitch < -45.0 { "down" } else { opposite(look(c.yaw)) }
        } else if six {
            face
        } else {
            opposite(look(c.yaw))
        };
        i = b.with(i, "facing", f);
    }
    if b.prop("face").is_some() {
        i = b.with(i, "face", match c.face { 1 => "floor", 0 => "ceiling", _ => "wall" });
    }
    // ---- fin1165 ---- JigsawBlock.getStateForPlacement: 앞 = 누른 면, 위 = (앞이 위·아래면) 가로 시선의 반대, 아니면 UP (FrontAndTop 이름 "앞_위")
    if b.prop("orientation").is_some() && n == "jigsaw" {
        let top = if c.face <= 1 { opposite(look(c.yaw)) } else { "up" };
        i = b.with(i, "orientation", &format!("{face}_{top}"));
    }
    if b.prop("half").is_some() {
        let h = if n.ends_with("_trapdoor") && !horiz { if c.face == 0 { "top" } else { "bottom" } } else if top { "top" } else { "bottom" };
        if b.get(i, "half").is_some_and(|v| v == "top" || v == "bottom") {
            i = b.with(i, "half", h);
        }
    }
    if b.prop("type").is_some() && n.ends_with("_slab") && b.get(i, "type") != Some("double") {
        i = b.with(i, "type", if top { "top" } else { "bottom" });
    }
    if b.prop("hanging").is_some() {
        i = b.with(i, "hanging", if c.face == 0 { "true" } else { "false" });
    }
    if b.prop("rotation").is_some() {
        let r = (((c.yaw + 180.0) * 16.0 / 360.0) + 0.5).floor() as i32 & 15;
        i = b.with(i, "rotation", &r.to_string());
    }
    if b.prop("waterlogged").is_some() {
        let water = matches!(c.replaced, 0x90 | 0x80);
        i = b.with(i, "waterlogged", if water { "true" } else { "false" });
    }
    i
}

/// 1.16 상태 하나에 규칙 (새 블록·1.8 번호 블록 둘 다 — 속성 정의는 전체 레지스트리 표)
fn rules16(s16: u32, c: &Ctx) -> u32 {
    // 새 블록이면 그 Blk, 아니면 전체 표의 정의로 임시 Blk
    if let Some((b, i)) = super::ext(up(s16)).filter(|(b, i)| b.s0 + *i as u32 == s16) {
        return b.s0 + rules(b, i, c) as u32;
    }
    let Some((name, props)) = super::props_of(s16) else { return s16 };
    let t = table();
    let Some((_, s0, defs, d)) = t.all.iter().find(|b| b.0 == name) else { return s16 };
    let tmp = Blk { name: name.to_string(), s0: *s0, id: 0, props: defs.clone(), res: 0.0, mat: String::new(), snd: String::new(), item: String::new(), def: *d as usize, st: vec![] };
    let _ = props;
    s0 + rules(&tmp, (s16 - s0) as usize, c) as u32
}

/// 벽 붙이 변형 이름 (StandingAndWallBlockItem: 옆면을 누르면)
fn wall_variant(name: &str) -> Option<String> {
    let n = name.strip_prefix("minecraft:").unwrap_or(name);
    let w = if let Some(p) = n.strip_suffix("_torch") {
        format!("{p}_wall_torch")
    } else if let Some(p) = n.strip_suffix("_sign") {
        format!("{p}_wall_sign")
    } else if let Some(p) = n.strip_suffix("_coral_fan") {
        format!("{p}_coral_wall_fan")
    } else {
        return None;
    };
    let w = format!("minecraft:{w}");
    super::table().all.iter().any(|b| b.0 == w).then_some(w)
}

/// ② 놓은 뒤 (use_block 의 set_block 다음): 확장 아이템이면 정품 규칙의 1.16 상태로 바꿔 넣고, 문이면 위 칸도.
/// `state` = 방금 놓은 서버 번호, `replaced` = 놓기 전 그 칸
pub fn after(srv: &mut Server, i: usize, item: i16, p: (i32, i32, i32), state: u16, replaced: u16, face: u8, cursor: (f32, f32, f32)) {
    if !super::on() {
        return;
    }
    let Some(name) = item_block_name(item) else { return };
    let c = Ctx { face, cursor, yaw: srv.players[i].yaw, pitch: srv.players[i].pitch, replaced };
    let (x, y, z) = p;
    // 겹 반 블록은 이미 끝
    if super::ext(state).is_some_and(|(b, k)| b.get(k, "type") == Some("double")) {
        return;
    }
    let mut target = if face >= 2 { wall_variant(name).unwrap_or_else(|| name.to_string()) } else { name.to_string() };
    // ---- fin1165 ---- BambooBlock.getStateForPlacement: 아래가 대나무·죽순이 아니면 죽순 (정품 전수 대조 — 잔디 위 대나무 = bamboo_sapling)
    if target.trim_start_matches("minecraft:") == "bamboo" && !matches!(super::props_of(srv.world.get16(x, y - 1, z)).map(|(n, _)| n.trim_start_matches("minecraft:")), Some("bamboo" | "bamboo_sapling")) {
        target = "minecraft:bamboo_sapling".to_string();
    }
    let Some(s0) = default_state(&target) else { return };
    let mut s = rules16(s0, &c);
    // ---- fin1165 ---- ScaffoldingBlock.getStateForPlacement: distance = getDistance (아래가 비계면 그 값, 아래 윗면이 단단하면 0, 옆 비계 +1, 최대 7),
    // bottom = distance != 0 && 아래가 비계 아님 (전수 대조: 잔디 위 = distance 0 · bottom false)
    if target.trim_start_matches("minecraft:") == "scaffolding" {
        let dist_of = |r: u32| super::props_of(r).filter(|(n, _)| n.ends_with(":scaffolding")).and_then(|(_, ps)| ps.iter().find(|(k, _)| *k == "distance").and_then(|(_, v)| v.parse::<u32>().ok()));
        let below = srv.world.get16(x, y - 1, z);
        let mut d = 7;
        if let Some(bd) = dist_of(below) {
            d = bd;
        } else if super::survive16::sturdy_up(srv.world.get(x, y - 1, z)) {
            d = 0;
        }
        if d != 0 {
            for (dx, dz) in [(0, -1), (0, 1), (-1, 0), (1, 0)] {
                if let Some(nd) = dist_of(srv.world.get16(x + dx, y, z + dz)) {
                    d = d.min(nd + 1);
                    if d == 1 {
                        break;
                    }
                }
            }
        }
        let bottom = d != 0 && dist_of(below).is_none();
        if let Some((name, props)) = super::props_of(s) {
            let ps: Vec<(String, String)> = props
                .iter()
                .map(|(k, v)| (k.to_string(), match *k { "distance" => d.to_string(), "bottom" => bottom.to_string(), _ => v.to_string() }))
                .collect();
            if let Some(t) = super::state_of(name, &ps) {
                s = t;
            }
        }
    }
    if srv.world.get16(x, y, z) != s {
        srv.world.set16(x, y, z, s);
    }
    // 표지판: 블록 엔티티 + 글 고치기 창 (SignItem.updateCustomBlockEntityTag → player.openTextEdit)
    if super::is_sign_id(srv.world.get(x, y, z) >> 4) {
        crate::tile::open_sign(srv, i, x, y, z);
    }
    // 문 경첩 (DoorBlock.getHinge): 옆 두 칸(아래·위)의 꽉 찬 충돌 블록 수와 옆 문, 아니면 맞은 점
    if let Some((b, k)) = super::ext(srv.world.get(x, y, z)) {
        if b.local().ends_with("_door") && b.get(k, "half") == Some("lower") {
            let h = hinge(srv, p, look(c.yaw), face, cursor, b);
            let k2 = b.with(k, "hinge", h);
            if k2 != k {
                srv.world.set(x, y, z, b.raw(k2));
            }
        }
    }
    // 문: 위 반쪽 (DoorBlock.setPlacedBy — half=upper, 나머지 속성 같음)
    if let Some((b, k)) = super::ext(srv.world.get(x, y, z)) {
        if b.local().ends_with("_door") && b.get(k, "half") == Some("lower") && srv.world.get(x, y + 1, z) >> 4 == 0 {
            let u = b.with(k, "half", "upper");
            srv.world.set(x, y + 1, z, b.raw(u));
        }
    }
    // ---- bug1165 ---- 다락문·문·울타리 문 getStateForPlacement 의 open·powered = 신호
    super::redstone::placed(srv, x, y, z);
}

/// ---- fin1165 ---- 옛 번호(1.12 짝 있는) 블록 아이템: 놓은 칸의 1.16 이름이 정품 BlockItem 의 블록과 다르면 그 이름으로 보존 칸.
/// 1.8 번호로 못 담는 것 — 침대 색(26 + 타일 색)·껍질 나무(17:12..)·머리 종류(144 + 타일)·금 간 모루·돌 반 블록·빈 화분.
/// 속성은 이름이 같은 것끼리 옮기고(방향·반쪽·물 잠김), 벽에 붙은 변형이면 `_wall_` 이름 (skeleton_wall_skull·white_wall_banner·oak_wall_sign).
/// 정품 대조: BlockItem.getPlacementState → Block.getStateForPlacement (블록 = 아이템 등록 이름), StandingAndWallBlockItem (벽 변형).
pub fn after_old(srv: &mut Server, i: usize, item: i16, damage: i16, p: (i32, i32, i32), extra: Option<(i32, i32, i32)>) {
    if !super::on() || item_block_name(item).is_some() {
        return;
    }
    let Some(want) = crate::v1165::tables::item16(item, damage).and_then(crate::v1165::tables::item_name16) else { return };
    if default_state(want).is_none() {
        return; // 이름이 블록이 아닌 아이템 (씨앗·레드스톤 가루 …)
    }
    for (x, y, z) in std::iter::once(p).chain(extra) {
        if let Some(s) = renamed(srv.world.get16(x, y, z), want) {
            srv.world.set16(x, y, z, s);
        }
    }
    // ---- fin1165 ---- 버섯 블록: 정품 BlockItem = 기본 상태(여섯 면 다 true — 1.8 메타 14 짝), 1.8 아이템 손상값 0 은 「안쪽」(다 false) 이었다
    if matches!(want, "brown_mushroom_block" | "red_mushroom_block") {
        if let Some(d) = default_state(want) {
            srv.world.set16(p.0, p.1, p.2, d);
        }
    }
    // 1.16 DirectionalBlock 류: 발사기·공급기·피스톤 = 가장 가까운 시선 방향의 반대 (BlockPlaceContext.getNearestLookingDirection — 1.8 은 2칸 안에서만 위·아래)
    // ---- fin1165 ---- 정품 전수 대조로 찾은 나머지 (같은 시선에서 정품 서버가 준 상태와 맞춤):
    //   CommandBlock = 가까운 시선 반대 · ObserverBlock = 가까운 시선 그대로 · AnvilBlock = 가로 시선.getClockWise ·
    //   FaceAttachedHorizontalDirectionalBlock(레버·단추) 바닥/천장 = 가로 시선 (1.8 은 반대)
    let (yaw, pitch) = (srv.players[i].yaw, srv.players[i].pitch);
    let cw = |d: &str| match d {
        "north" => "east",
        "east" => "south",
        "south" => "west",
        _ => "north",
    };
    let f: Option<&str> = match want {
        "dispenser" | "dropper" | "piston" | "sticky_piston" | "command_block" | "chain_command_block" | "repeating_command_block" => Some(opposite(nearest_look(yaw, pitch))),
        "observer" => Some(nearest_look(yaw, pitch)),
        "anvil" | "chipped_anvil" | "damaged_anvil" => Some(cw(look(yaw))),
        "lever" | "stone_button" | "oak_button" => {
            let cur = srv.world.get16(p.0, p.1, p.2);
            super::props_of(cur).and_then(|(_, ps)| ps.iter().find(|(k, _)| *k == "face").map(|(_, v)| *v != "wall")).unwrap_or(false).then(|| look(yaw))
        }
        _ => None,
    };
    if let Some(f) = f {
        let (x, y, z) = p;
        let cur = srv.world.get16(x, y, z);
        if let Some((name, props)) = super::props_of(cur) {
            let ps: Vec<(String, String)> = props.iter().map(|(k, v)| (k.to_string(), if *k == "facing" { f.to_string() } else { v.to_string() })).collect();
            if let Some(s) = super::state_of(name, &ps).filter(|&s| s != cur) {
                srv.world.set16(x, y, z, s);
            }
        }
    }
}

/// Direction.orderedByNearest(entity)[0] — 시선 벡터의 가장 큰 성분 축 (1.8 yaw/pitch 도 정품과 같은 꼴: pitch 양수 = 아래)
pub fn nearest_look(yaw: f32, pitch: f32) -> &'static str {
    let (yr, pr) = (yaw.to_radians(), pitch.to_radians());
    let (dx, dy, dz) = (-yr.sin() * pr.cos(), -pr.sin(), yr.cos() * pr.cos());
    let (ax, ay, az) = (dx.abs(), dy.abs(), dz.abs());
    if ay >= ax && ay >= az {
        if dy < 0.0 { "down" } else { "up" }
    } else if ax >= az {
        if dx < 0.0 { "west" } else { "east" }
    } else if dz < 0.0 {
        "north"
    } else {
        "south"
    }
}

/// 상태 `cur` 를 블록 `want`(아이템 이름) 로 — 같으면 None
pub fn renamed(cur: u32, want: &str) -> Option<u32> {
    let (cname, cprops) = super::props_of(cur)?;
    let cname = cname.trim_start_matches("minecraft:");
    if cname == "air" {
        return None;
    }
    let target = if cname.contains("wall_") && !want.contains("wall_") {
        let (a, b) = want.rsplit_once('_')?;
        format!("{a}_wall_{b}")
    } else {
        want.to_string()
    };
    if cname == target {
        return None;
    }
    let (_, dprops) = super::props_of(default_state(&target)?)?;
    let props: Vec<(String, String)> = dprops.iter().map(|(k, v)| (k.to_string(), cprops.iter().find(|c| c.0 == *k).map_or(*v, |c| c.1).to_string())).collect();
    super::state_of(&format!("minecraft:{target}"), &props)
}

fn step(d: &str) -> (i32, i32) {
    match d {
        "north" => (0, -1),
        "south" => (0, 1),
        "west" => (-1, 0),
        _ => (1, 0),
    }
}

/// Block.isCollisionShapeFullBlock 근사: 확장 블록은 충돌 모양이 꽉 찬 상자 하나, 1.8 번호는 isOpaqueCube (미확인: 유리·잎처럼 투명한데 충돌은 꽉 찬 블록)
fn full_block(raw: u16) -> bool {
    if raw >= super::EXT_RAW_FIRST {
        return super::boxes(raw).is_some_and(|b| b.len() == 1 && b[0] == [0.0, 0.0, 0.0, 1.0, 1.0, 1.0]);
    }
    crate::block::row(raw >> 4).opaque_cube
}

/// DoorBlock.getHinge (1.16.5) 그대로
fn hinge(srv: &Server, p: (i32, i32, i32), dir: &str, face: u8, cursor: (f32, f32, f32), door: &Blk) -> &'static str {
    hinge_by(srv, p, dir, face, cursor, &|r: u16| super::ext(r).is_some_and(|(b, k)| std::ptr::eq(b, door) && b.get(k, "half") == Some("lower")))
}

/// ---- fin1165 ---- 옛 번호 문(64·71·193..197)도 1.16 모드면 정품 DoorBlock.getHinge (1.8 zb.a 와 맞은 점 규칙이 다르다 — 전수 대조 p3)
pub fn hinge_old(srv: &Server, p: (i32, i32, i32), yaw: f32, face: u8, cursor: (f32, f32, f32), id: u16) -> &'static str {
    hinge_by(srv, p, look(yaw), face, cursor, &|r: u16| r >> 4 == id && r & 8 == 0)
}

fn hinge_by(srv: &Server, p: (i32, i32, i32), dir: &str, face: u8, cursor: (f32, f32, f32), lower_door: &dyn Fn(u16) -> bool) -> &'static str {
    let (x, y, z) = p;
    let cw = match dir { "north" => "east", "east" => "south", "south" => "west", _ => "north" };
    let ccw = opposite(cw);
    let (ax, az) = step(ccw);
    let (bx, bz) = step(cw);
    let g = |dx: i32, dy: i32, dz: i32| srv.world.get(x + dx, y + dy, z + dz);
    let n = |r: u16| full_block(r) as i32;
    let i = -n(g(ax, 0, az)) - n(g(ax, 1, az)) + n(g(bx, 0, bz)) + n(g(bx, 1, bz));
    let flag = lower_door(g(ax, 0, az));
    let flag1 = lower_door(g(bx, 0, bz));
    if !((!flag || flag1) && i <= 0) {
        return "right";
    }
    if !((!flag1 || flag) && i >= 0) {
        return "left";
    }
    // 맞은 점 (누른 블록 + 커서) − 놓은 칸
    let fo = [(0, -1, 0), (0, 1, 0), (0, 0, -1), (0, 0, 1), (-1, 0, 0), (1, 0, 0)][face.min(5) as usize];
    let (cx, cz) = (x - fo.0, z - fo.2);
    let d0 = (cx as f64 + cursor.0 as f64) - x as f64;
    let d1 = (cz as f64 + cursor.2 as f64) - z as f64;
    let (j, k) = step(dir);
    if (j >= 0 || !(d1 < 0.5)) && (j <= 0 || !(d1 > 0.5)) && (k >= 0 || !(d0 > 0.5)) && (k <= 0 || !(d0 < 0.5)) {
        "left"
    } else {
        "right"
    }
}

/// 이 상태에서 물이 흘러나오나 (waterlogged=true 인 1.16 상태) — 미확인: 물 흐름 쪽(liquid)은 아직 이 칸을 물 원천으로 보지 않는다
pub fn waterlogged(s16: u32) -> bool {
    super::props_of(s16).is_some_and(|(_, p)| p.iter().any(|(k, v)| *k == "waterlogged" && *v == "true"))
}

#[cfg(test)]
pub fn tests_rules(s16: u32, c: &Ctx) -> u32 {
    rules16(s16, c)
}
