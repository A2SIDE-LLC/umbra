//! ---- mods v6 서버 ---- import 모듈 `mc_srv_data` (묶음 `server`, isrv 만 — 클라는 트랩). docs/lanes/mods-v6-server.md §1 표.
//!
//! 서버 상태 읽기·쓰기. `mc_srv_block` 과 같이 **훅·`mc_server_tick`·`mc_server_event` 안에서만** 서버를 본다 (밖이면 -1).
//! 등록류(`cmd_register`·`ench_register`)만 `mc_server_init` 에서도 된다.
//!
//! 정품 동작을 다시 만들지 않는다: 바꾸는 함수는 정품 길과 같은 isrv 함수를 부른다 — 피해는 tick::hurt_ex / living::hurt_mob
//! (pr.a(ow, float) attackEntityFrom), 순간이동은 /tp(CommandTeleport), NBT 합치기는 /entitydata·/blockdata, 효과는 /effect,
//! 장비는 /replaceitem, 날씨·시간·게임 규칙·스폰은 그 정품 명령을 **콘솔로** (출력은 버림, 성공/실패만). 아이템·NBT 는 정품 이진 NBT
//! (`nbt::write` 루트 이름 "" 컴파운드, 아이템은 zx.b(dn) writeToNBT 모양 `{id:"minecraft:…",Count,Damage,tag}`).

use super::run::{mem_of, slice, SState};
use crate::nbt::{Compound, Tag};
use crate::proto::{Item, Out};
use crate::server::Server;
use wasmtime::{Caller, Linker};

const M: &str = super::MOD_SRV_DATA;

/// 모드가 플레이어에 남기는 바이트 한도 (player NBT `Gesshoku.<모드id>`)
pub const PDATA_MAX: usize = 16 << 10;
/// 명령 출력 한도
pub const EXEC_OUT_MAX: usize = 32 << 10;

fn server<'a>(c: &mut Caller<'_, SState>) -> Option<&'a mut Server> {
    let p = c.data().srv;
    if p == 0 {
        return None;
    }
    // 안전: logic.rs·event.rs 가 &mut Server 에서 얻은 주소를 모드 호출 동안만 두고, 그동안 바깥은 서버를 만지지 않는다
    Some(unsafe { &mut *(p as *mut Server) })
}

fn put(mem: &mut [u8], p: i32, b: &[u8]) -> bool {
    let p = p as u32 as usize;
    match p.checked_add(b.len()).and_then(|e| mem.get_mut(p..e)) {
        Some(d) => {
            d.copy_from_slice(b);
            true
        }
        None => false,
    }
}

/// 바이트를 모드 메모리에 (cap 까지 앞부분) — 돌려주는 값 = 전체 길이
fn out(c: &mut Caller<'_, SState>, p: i32, cap: i32, b: &[u8]) -> i32 {
    let Some((mem, _)) = mem_of(c) else { return -1 };
    let n = b.len().min(cap.max(0) as usize);
    if !put(mem, p, &b[..n]) {
        return -1;
    }
    b.len() as i32
}

fn read_bytes(c: &mut Caller<'_, SState>, p: i32, n: i32, max: usize) -> Option<Vec<u8>> {
    let (mem, _) = mem_of(c)?;
    slice(mem, p, n).filter(|b| b.len() <= max).map(|b| b.to_vec())
}

fn read_str(c: &mut Caller<'_, SState>, p: i32, n: i32, max: usize) -> Option<String> {
    String::from_utf8(read_bytes(c, p, n, max)?).ok()
}

fn finite(v: &[f64]) -> bool {
    v.iter().all(|x| x.is_finite())
}

fn loaded(srv: &Server, x: i32, y: i32, z: i32) -> bool {
    (0..256).contains(&y) && srv.world.is_loaded(x >> 4, z >> 4)
}

pub fn pidx(srv: &Server, eid: i32) -> Option<usize> {
    srv.players.iter().position(|p| p.joined && p.eid == eid)
}

fn midx(srv: &Server, eid: i32) -> Option<usize> {
    srv.mobs.list.iter().position(|m| m.eid == eid && !m.removed)
}

/// 정품 명령의 대상 글자: 플레이어 = 이름, 몹 = UUID 문자열 (cmd_sel 이 UUID 로 찾는다)
fn target(srv: &Server, eid: i32) -> Option<String> {
    if let Some(i) = pidx(srv, eid) {
        return Some(srv.players[i].name.clone());
    }
    midx(srv, eid).map(|i| crate::level::uuid_string(srv.mobs.list[i].uuid))
}

/// 콘솔로 정품 명령 하나 (출력은 줄 목록) — (성공, 줄)
pub fn console(srv: &mut Server, line: &str) -> (bool, Vec<String>) {
    // ---- 버전 사슬 ---- 모드 API 가 속으로 쓰는 명령(blockdata·entitydata …)은 그 버전 정품 명령표와 무관하게 돈다 (모드 ABI = 1.8.9)
    let out = crate::ver::internal(|| crate::cmd::run(srv, None, line));
    (!crate::cmd::failed(&out), out)
}

fn ok(b: bool) -> i32 {
    if b {
        0
    } else {
        -1
    }
}

/// 이진 NBT (루트 이름 "") → 컴파운드
fn nbt_in(b: &[u8]) -> Option<Compound> {
    if b.is_empty() {
        return Some(Compound::new());
    }
    crate::nbt::read(b).ok()
}

/// 아이템 이진 NBT (빈 바이트 = 빈칸)
fn item_in(b: &[u8]) -> Result<Option<Item>, ()> {
    if b.is_empty() {
        return Ok(None);
    }
    let c = crate::nbt::read(b).map_err(|_| ())?;
    let it = Item::from_nbt(&c).ok_or(())?;
    if crate::block::item(it.id as i32).is_none() {
        return Err(());
    }
    Ok(Some(it))
}

fn item_out(it: Option<&Item>) -> Vec<u8> {
    match it {
        Some(it) => crate::nbt::write(&it.to_nbt(None)),
        None => Vec::new(),
    }
}

/// 정품 replaceitem 의 슬롯 이름 (장비 순서 0 손 1 발 2 다리 3 가슴 4 머리 — pk.p(int) getEquipmentInSlot)
fn equip_slot_name(slot: i32) -> Option<&'static str> {
    Some(match slot {
        0 => "slot.weapon",
        1 => "slot.armor.feet",
        2 => "slot.armor.legs",
        3 => "slot.armor.chest",
        4 => "slot.armor.head",
        _ => return None,
    })
}

/// 아이템 → replaceitem 인수 `이름 개수 손상값 {태그}`
fn item_args(it: &Item) -> Option<String> {
    let r = crate::block::item(it.id as i32)?;
    let name = if r.name.contains(':') { r.name.to_string() } else { format!("minecraft:{}", r.name) };
    let tag = it.tag.as_ref().map(|t| format!(" {}", crate::snbt::write(t))).unwrap_or_default();
    Some(format!("{name} {} {}{tag}", it.count, it.damage))
}

/// 플레이어 창 0 칸 (-1 = 손에 든 칸)
fn inv_slot(srv: &Server, i: usize, slot: i32) -> Option<usize> {
    let s = if slot == -1 { 36 + srv.players[i].inv.held as i32 } else { slot };
    (1..45).contains(&s).then_some(s as usize)
}

// ------------------------------------------------------------------ 마법 부여

/// 아이템의 모드 마법 부여 (`tag.Gesshoku.Ench` = {"모드id:이름": Short 단계})
pub fn custom_ench_level(it: Option<&Item>, name: &str) -> i32 {
    it.and_then(|i| i.tag.as_ref()).and_then(|t| t.compound("Gesshoku")).and_then(|g| g.compound("Ench")).and_then(|e| e.get(name)).and_then(|t| t.int()).unwrap_or(0) as i32
}

/// 정품 마법 부여 이름 → 번호 (aci 의 이름 표, `minecraft:` 는 있어도 없어도)
pub fn vanilla_ench_id(name: &str) -> Option<i16> {
    let n = name.strip_prefix("minecraft:").unwrap_or(name);
    if let Ok(v) = n.parse::<i16>() {
        return Some(v);
    }
    Some(match n {
        "protection" => 0,
        "fire_protection" => 1,
        "feather_falling" => 2,
        "blast_protection" => 3,
        "projectile_protection" => 4,
        "respiration" => 5,
        "aqua_affinity" => 6,
        "thorns" => 7,
        "depth_strider" => 8,
        "sharpness" => 16,
        "smite" => 17,
        "bane_of_arthropods" => 18,
        "knockback" => 19,
        "fire_aspect" => 20,
        "looting" => 21,
        "efficiency" => 32,
        "silk_touch" => 33,
        "unbreaking" => 34,
        "fortune" => 35,
        "power" => 48,
        "punch" => 49,
        "flame" => 50,
        "infinity" => 51,
        "luck_of_the_sea" => 61,
        "lure" => 62,
        _ => return None,
    })
}

/// 모드 마법 부여 붙이기: Gesshoku.Ench 에 단계, 정품 클라가 반짝이도록 빈 `ench` 목록 (zx.w isItemEnchanted = ench 키가 있으면 참 — 툴팁 줄은 없음)
pub fn add_custom_ench(it: &mut Item, name: &str, lvl: i32) {
    let t = it.tag.get_or_insert_with(Compound::new);
    if !matches!(t.get("ench"), Some(Tag::List(..))) {
        t.set("ench", Tag::List(10, Vec::new()));
    }
    if !matches!(t.get("Gesshoku"), Some(Tag::Compound(_))) {
        t.set("Gesshoku", Tag::Compound(Compound::new()));
    }
    let g = t.compound_mut("Gesshoku").unwrap();
    if !matches!(g.get("Ench"), Some(Tag::Compound(_))) {
        g.set("Ench", Tag::Compound(Compound::new()));
    }
    let e = g.compound_mut("Ench").unwrap();
    if lvl <= 0 {
        e.remove(name);
    } else {
        e.set(name, Tag::Short(lvl.min(32767) as i16));
    }
}

// ------------------------------------------------------------------ 엔티티 읽기

/// 96바이트 LE (문서 §1 「info」)
fn ent_info(srv: &Server, eid: i32) -> Option<[u8; 96]> {
    let mut o = [0u8; 96];
    let f64_ = |o: &mut [u8; 96], at: usize, v: f64| o[at..at + 8].copy_from_slice(&v.to_le_bytes());
    let f32_ = |o: &mut [u8; 96], at: usize, v: f32| o[at..at + 4].copy_from_slice(&v.to_le_bytes());
    let i32_ = |o: &mut [u8; 96], at: usize, v: i32| o[at..at + 4].copy_from_slice(&v.to_le_bytes());
    if let Some(i) = pidx(srv, eid) {
        let p = &srv.players[i];
        i32_(&mut o, 0, 1);
        let inv = p.creative() || p.spectator();
        i32_(&mut o, 4, (p.on_ground as i32) | if !p.dead { 2 } else { 0 } | if inv { 4 } else { 0 } | if p.sneaking { 8 } else { 0 });
        f64_(&mut o, 8, p.x);
        f64_(&mut o, 16, p.y);
        f64_(&mut o, 24, p.z);
        f64_(&mut o, 32, p.vel.x);
        f64_(&mut o, 40, p.vel.y);
        f64_(&mut o, 48, p.vel.z);
        f32_(&mut o, 56, p.yaw);
        f32_(&mut o, 60, p.pitch);
        f32_(&mut o, 64, p.health);
        f32_(&mut o, 68, 20.0);
        f32_(&mut o, 72, 0.6);
        f32_(&mut o, 76, 1.8);
        i32_(&mut o, 80, p.hurt_time);
        i32_(&mut o, 84, p.fire);
        return Some(o);
    }
    if let Some(i) = midx(srv, eid) {
        let m = &srv.mobs.list[i];
        i32_(&mut o, 0, 2);
        i32_(&mut o, 4, (m.b.on_ground as i32) | if m.alive() { 2 } else { 0 });
        f64_(&mut o, 8, m.b.pos.x);
        f64_(&mut o, 16, m.b.pos.y);
        f64_(&mut o, 24, m.b.pos.z);
        f64_(&mut o, 32, m.b.vel.x);
        f64_(&mut o, 40, m.b.vel.y);
        f64_(&mut o, 48, m.b.vel.z);
        f32_(&mut o, 56, m.yaw);
        f32_(&mut o, 60, m.pitch);
        f32_(&mut o, 64, m.health);
        f32_(&mut o, 68, m.max_health());
        f32_(&mut o, 72, m.b.width);
        f32_(&mut o, 76, m.b.height);
        i32_(&mut o, 80, m.hurt_time);
        return Some(o);
    }
    let e = srv.entities.iter().find(|e| e.eid == eid && !e.removed)?;
    i32_(&mut o, 0, if matches!(e.kind, crate::entity::Kind::Item { .. }) { 3 } else { 4 });
    i32_(&mut o, 4, (e.on_ground as i32) | 2);
    f64_(&mut o, 8, e.x);
    f64_(&mut o, 16, e.y);
    f64_(&mut o, 24, e.z);
    f64_(&mut o, 32, e.vx);
    f64_(&mut o, 40, e.vy);
    f64_(&mut o, 48, e.vz);
    f32_(&mut o, 56, e.yaw);
    f32_(&mut o, 60, e.pitch);
    f32_(&mut o, 72, e.w);
    f32_(&mut o, 76, e.h);
    Some(o)
}

fn ent_type(srv: &Server, eid: i32) -> Option<String> {
    if pidx(srv, eid).is_some() {
        return Some("Player".into());
    }
    if let Some(i) = midx(srv, eid) {
        return Some(super::event::mob_type(&srv.mobs.list[i]));
    }
    srv.entities.iter().find(|e| e.eid == eid && !e.removed).map(|e| match e.kind {
        crate::entity::Kind::Item { .. } => "Item".into(),
        crate::entity::Kind::Falling { .. } => "FallingSand".into(),
    })
}

fn ent_nbt(srv: &Server, eid: i32) -> Option<Compound> {
    if let Some(i) = pidx(srv, eid) {
        return Some(srv.players[i].save_nbt(srv.world.dim));
    }
    if let Some(i) = midx(srv, eid) {
        return Some(crate::mob::store::write(&srv.mobs.list[i]));
    }
    srv.entities.iter().find(|e| e.eid == eid && !e.removed).map(crate::entity::write_tag)
}

/// 상자 안 엔티티 (mask 1 플레이어 2 몹 4 아이템·떨어지는 블록), 가까운 순
fn near(srv: &Server, x: f64, y: f64, z: f64, r: f64, mask: i32) -> Vec<i32> {
    let r2 = r * r;
    let mut v: Vec<(f64, i32)> = Vec::new();
    let d2 = |a: f64, b: f64, c: f64| (a - x).powi(2) + (b - y).powi(2) + (c - z).powi(2);
    if mask & 1 != 0 {
        v.extend(srv.players.iter().filter(|p| p.joined && !p.dead).map(|p| (d2(p.x, p.y, p.z), p.eid)));
    }
    if mask & 2 != 0 {
        v.extend(srv.mobs.list.iter().filter(|m| !m.removed).map(|m| (d2(m.b.pos.x, m.b.pos.y, m.b.pos.z), m.eid)));
    }
    if mask & 4 != 0 {
        v.extend(srv.entities.iter().filter(|e| !e.removed).map(|e| (d2(e.x, e.y, e.z), e.eid)));
    }
    v.retain(|(d, _)| *d <= r2);
    v.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    v.into_iter().map(|(_, e)| e).collect()
}

/// 피해 원인 번호 → 몹 쪽 Source (때린 쪽이 있으면 그 eid)
fn mob_source(srv: &Server, src: i32, by: i32) -> crate::mob::living::Source {
    use crate::mob::living::Source as S;
    match src {
        1 if pidx(srv, by).is_some() => S::Player { eid: by },
        2 => match srv.mobs.list.iter().find(|m| m.eid == by) {
            Some(m) => S::Mob { eid: by, kind: m.kind },
            None => S::OutOfWorld,
        },
        3 => S::Arrow { shooter: (by >= 0).then_some(by), player: pidx(srv, by).is_some(), kind: None },
        4 => S::Explosion { by: (by >= 0).then_some(by) },
        5 => S::OnFire,
        6 => S::Lava,
        7 => S::Drown,
        8 => S::Fall,
        10 if by >= 0 => S::Magic { by },
        10 => S::PotionMagic,
        11 => S::InWall,
        // 0·9 그 밖: 정품 ow.j(generic) 자리 — isrv 몹 쪽에는 generic 이 없어 outOfWorld 로 (갑옷 무시) — 미확인 차이
        _ => S::OutOfWorld,
    }
}

/// 원인 번호 → 플레이어 죽음 JSON (정품 ow.b(pr) getDeathMessage 키)
fn player_death_json(srv: &Server, i: usize, src: i32, by: i32) -> (String, bool) {
    let name = srv.players[i].name.clone();
    let by_name = pidx(srv, by).map(|k| serde_json::json!(srv.players[k].name)).or_else(|| midx(srv, by).map(|k| serde_json::json!({"translate": srv.mobs.list[k].kind.lang()})));
    let (key, armor) = match src {
        1 if by_name.is_some() => ("death.attack.player", true),
        2 if by_name.is_some() => ("death.attack.mob", true),
        3 if by_name.is_some() => ("death.attack.arrow", true),
        4 => (if by_name.is_some() { "death.attack.explosion.player" } else { "death.attack.explosion" }, true),
        5 => ("death.attack.onFire", false),
        6 => ("death.attack.lava", false),
        7 => ("death.attack.drown", false),
        8 => ("death.attack.fall", false),
        9 => ("death.attack.outOfWorld", false),
        10 => ("death.attack.magic", false),
        11 => ("death.attack.inWall", false),
        _ => ("death.attack.generic", true),
    };
    let with = match by_name {
        Some(b) if matches!(src, 1..=4) => serde_json::json!([name, b]),
        _ => serde_json::json!([name]),
    };
    (serde_json::json!({"translate": key, "with": with}).to_string(), armor)
}

pub fn link(l: &mut Linker<SState>) {
    // ---------------------------------------------------------- 블록
    l.func_wrap(M, "block", |mut c: Caller<'_, SState>, x: i32, y: i32, z: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        if !loaded(srv, x, y, z) {
            return -1;
        }
        srv.world.get(x, y, z) as i32
    })
    .unwrap();
    // setBlockState(…, 3) 또는 (…, 2) — mc_srv_block.set/set_quiet 과 같은 길 (정품 표에 있는 상태·살아 있는 v5 상태만)
    l.func_wrap(M, "set_block", |mut c: Caller<'_, SState>, x: i32, y: i32, z: i32, state: i32, notify: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        if !loaded(srv, x, y, z) || !(0..65536).contains(&state) || !super::srvblock::valid_state(state as u16) {
            return -1;
        }
        if notify != 0 {
            crate::tick::set_block(srv, x, y, z, state as u16);
        } else {
            crate::tick::set_block_quiet(srv, x, y, z, state as u16);
        }
        0
    })
    .unwrap();
    // 타일 엔티티 NBT (정품 akw.b(dn) writeToNBT 모양) — 없으면 -1
    l.func_wrap(M, "tile_get", |mut c: Caller<'_, SState>, x: i32, y: i32, z: i32, p: i32, cap: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let Some(t) = crate::tile::get_nbt(srv, x, y, z) else { return -1 };
        let b = crate::nbt::write(&t);
        out(&mut c, p, cap, &b)
    })
    .unwrap();
    // /blockdata x y z {태그} (정품 CommandBlockData s: 키를 덮고 x·y·z 는 그대로, S35)
    l.func_wrap(M, "tile_merge", |mut c: Caller<'_, SState>, x: i32, y: i32, z: i32, p: i32, n: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let Some(t) = read_bytes(&mut c, p, n, 64 << 10).and_then(|b| nbt_in(&b)) else { return -1 };
        let (good, _) = console(srv, &format!("blockdata {x} {y} {z} {}", crate::snbt::write(&t)));
        ok(good)
    })
    .unwrap();

    // ---------------------------------------------------------- 엔티티
    l.func_wrap(M, "near", |mut c: Caller<'_, SState>, x: f64, y: f64, z: f64, r: f64, mask: i32, p: i32, cap: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        if !finite(&[x, y, z, r]) || r < 0.0 {
            return -1;
        }
        let v = near(srv, x, y, z, r.min(512.0), mask);
        let b: Vec<u8> = v.iter().take(cap.max(0) as usize).flat_map(|e| e.to_le_bytes()).collect();
        let Some((mem, _)) = mem_of(&mut c) else { return -1 };
        if !put(mem, p, &b) {
            return -1;
        }
        v.len() as i32
    })
    .unwrap();
    l.func_wrap(M, "info", |mut c: Caller<'_, SState>, eid: i32, p: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let Some(b) = ent_info(srv, eid) else { return -1 };
        if out(&mut c, p, 96, &b) == 96 {
            0
        } else {
            -1
        }
    })
    .unwrap();
    l.func_wrap(M, "type_name", |mut c: Caller<'_, SState>, eid: i32, p: i32, cap: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let Some(t) = ent_type(srv, eid) else { return -1 };
        out(&mut c, p, cap, t.as_bytes())
    })
    .unwrap();
    // 정품 pk.e(dn) writeToNBT (플레이어 = playerdata 모양, 몹 = 청크 저장 모양)
    l.func_wrap(M, "nbt_get", |mut c: Caller<'_, SState>, eid: i32, p: i32, cap: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let Some(t) = ent_nbt(srv, eid) else { return -1 };
        out(&mut c, p, cap, &crate::nbt::write(&t))
    })
    .unwrap();
    // /entitydata <UUID> {태그} (정품 CommandEntityData ac — 플레이어는 정품처럼 거절)
    l.func_wrap(M, "nbt_merge", |mut c: Caller<'_, SState>, eid: i32, p: i32, n: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let Some(t) = read_bytes(&mut c, p, n, 64 << 10).and_then(|b| nbt_in(&b)) else { return -1 };
        if pidx(srv, eid).is_some() {
            return -1;
        }
        let Some(tg) = target(srv, eid) else { return -1 };
        let (good, _) = console(srv, &format!("entitydata {tg} {}", crate::snbt::write(&t)));
        ok(good)
    })
    .unwrap();
    // /summon 이름 x y z {태그} (정품 CommandSummon bb — EntityList 이름 또는 v5 `모드id:이름`). 새 eid (모르면 0), 실패 -1
    l.func_wrap(M, "spawn", |mut c: Caller<'_, SState>, np: i32, nl: i32, x: f64, y: f64, z: f64, tp: i32, tl: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let Some(name) = read_str(&mut c, np, nl, 64).filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b':' | b'.'))) else { return -1 };
        let Some(t) = read_bytes(&mut c, tp, tl, 64 << 10).and_then(|b| nbt_in(&b)) else { return -1 };
        if !finite(&[x, y, z]) {
            return -1;
        }
        let before_m: std::collections::HashSet<i32> = srv.mobs.list.iter().map(|m| m.eid).collect();
        let before_e: std::collections::HashSet<i32> = srv.entities.iter().map(|e| e.eid).collect();
        let tag = if t.0.is_empty() { String::new() } else { format!(" {}", crate::snbt::write(&t)) };
        let (good, _) = console(srv, &format!("summon {name} {x} {y} {z}{tag}"));
        if !good {
            return -1;
        }
        srv.mobs.list.iter().map(|m| m.eid).find(|e| !before_m.contains(e)).or_else(|| srv.entities.iter().map(|e| e.eid).find(|e| !before_e.contains(e))).unwrap_or(0)
    })
    .unwrap();
    // pk.J setDead (플레이어는 안 됨)
    l.func_wrap(M, "remove", |mut c: Caller<'_, SState>, eid: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        if let Some(i) = midx(srv, eid) {
            srv.mobs.list[i].removed = true;
            return 0;
        }
        match srv.entities.iter_mut().find(|e| e.eid == eid && !e.removed) {
            Some(e) => {
                e.removed = true;
                0
            }
            None => -1,
        }
    })
    .unwrap();
    // /tp <대상> x y z yaw pitch (정품 CommandTeleport ao — 플레이어 S08, 몹 setLocationAndAngles)
    l.func_wrap(M, "teleport", |mut c: Caller<'_, SState>, eid: i32, x: f64, y: f64, z: f64, yaw: f32, pitch: f32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        if !finite(&[x, y, z, yaw as f64, pitch as f64]) {
            return -1;
        }
        let Some(tg) = target(srv, eid) else { return -1 };
        let (good, _) = console(srv, &format!("tp {tg} {x} {y} {z} {yaw} {pitch}"));
        ok(good)
    })
    .unwrap();
    // pk.v setVelocity + velocityChanged (플레이어는 S12 — 정품 트래커가 lf 에 보내는 것과 같은 꼴)
    l.func_wrap(M, "motion", |mut c: Caller<'_, SState>, eid: i32, mx: f64, my: f64, mz: f64| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        if !finite(&[mx, my, mz]) {
            return -1;
        }
        let (mx, my, mz) = (mx.clamp(-10.0, 10.0), my.clamp(-10.0, 10.0), mz.clamp(-10.0, 10.0));
        if let Some(i) = pidx(srv, eid) {
            srv.players[i].vel = crate::mob::phys::DVec3::new(mx, my, mz);
            let q = |v: f64| (v.clamp(-3.9, 3.9) * 8000.0) as i16;
            let mut o = Out::id(0x12);
            o.varint(eid).i16(q(mx)).i16(q(my)).i16(q(mz));
            srv.players[i].conn.send(o);
            return 0;
        }
        if let Some(i) = midx(srv, eid) {
            let m = &mut srv.mobs.list[i];
            m.b.vel = crate::mob::phys::DVec3::new(mx, my, mz);
            m.track.velocity_changed = true;
            return 0;
        }
        -1
    })
    .unwrap();
    // 정품 피해 길 pr.a(ow, float) attackEntityFrom: 플레이어 tick::hurt_ex, 몹 living::hurt_mob. 들어갔으면 1, 막혔으면 0
    l.func_wrap(M, "damage", |mut c: Caller<'_, SState>, eid: i32, amount: f32, src: i32, by: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        if !amount.is_finite() || amount < 0.0 {
            return -1;
        }
        if let Some(i) = pidx(srv, eid) {
            let (json, armor) = player_death_json(srv, i, src, by);
            super::event::set_attacker(by);
            return crate::tick::hurt_ex(srv, i, amount, &json, armor).is_some() as i32;
        }
        if midx(srv, eid).is_some() {
            let s = mob_source(srv, src, by);
            return crate::mob::living::hurt_mob(srv, eid, amount, s, None, None) as i32;
        }
        -1
    })
    .unwrap();
    // pr.h(float) heal (최대 체력까지)
    l.func_wrap(M, "heal", |mut c: Caller<'_, SState>, eid: i32, amount: f32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        if !amount.is_finite() || amount < 0.0 {
            return -1;
        }
        if let Some(i) = pidx(srv, eid) {
            if srv.players[i].dead || srv.players[i].health <= 0.0 {
                return -1;
            }
            srv.players[i].health = (srv.players[i].health + amount).min(20.0);
            srv.send_health(i);
            return 0;
        }
        if let Some(i) = midx(srv, eid) {
            let m = &mut srv.mobs.list[i];
            if m.health <= 0.0 {
                return -1;
            }
            m.health = (m.health + amount).min(m.max_health());
            m.meta_dirty = true;
            return 0;
        }
        -1
    })
    .unwrap();
    // /effect <대상> id 초 세기 숨김 (정품 CommandEffect x). 초 0 = 그 효과 지우기
    l.func_wrap(M, "effect", |mut c: Caller<'_, SState>, eid: i32, id: i32, secs: i32, amp: i32, hide: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        if !(1..=23).contains(&id) || !(0..=1_000_000).contains(&secs) || !(0..=255).contains(&amp) {
            return -1;
        }
        let Some(tg) = target(srv, eid) else { return -1 };
        let line = if secs == 0 { format!("effect {tg} {id} 0") } else { format!("effect {tg} {id} {secs} {amp} {}", hide != 0) };
        let (good, _) = console(srv, &line);
        ok(good)
    })
    .unwrap();
    // 몹 이름표 (CustomName — /entitydata 길). 빈 글 = 지우기
    l.func_wrap(M, "set_name", |mut c: Caller<'_, SState>, eid: i32, p: i32, n: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let Some(name) = read_str(&mut c, p, n, 256) else { return -1 };
        if pidx(srv, eid).is_some() {
            return -1;
        }
        let Some(tg) = target(srv, eid) else { return -1 };
        let mut t = Compound::new();
        t.set("CustomName", Tag::Str(name.clone()));
        t.set("CustomNameVisible", Tag::Byte(!name.is_empty() as i8));
        let (good, _) = console(srv, &format!("entitydata {tg} {}", crate::snbt::write(&t)));
        ok(good)
    })
    .unwrap();
    // 장비 0 손 1 발 2 다리 3 가슴 4 머리 (pk.p getEquipmentInSlot) — 아이템 NBT, 빈칸 0
    l.func_wrap(M, "equip_get", |mut c: Caller<'_, SState>, eid: i32, slot: i32, p: i32, cap: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        if !(0..5).contains(&slot) {
            return -1;
        }
        let it = if let Some(i) = pidx(srv, eid) {
            let inv = &srv.players[i].inv;
            if slot == 0 {
                inv.held_item().cloned()
            } else {
                inv.armor[slot as usize - 1].clone()
            }
        } else if let Some(i) = midx(srv, eid) {
            srv.mobs.list[i].equipment[slot as usize].clone()
        } else {
            return -1;
        };
        out(&mut c, p, cap, &item_out(it.as_ref()))
    })
    .unwrap();
    // /replaceitem entity <대상> slot.… (정품 CommandReplaceItem bg). 빈 바이트 = 비우기 (air)
    l.func_wrap(M, "equip_set", |mut c: Caller<'_, SState>, eid: i32, slot: i32, p: i32, n: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let Some(b) = read_bytes(&mut c, p, n, 64 << 10) else { return -1 };
        let Ok(it) = item_in(&b) else { return -1 };
        let (Some(sn), Some(tg)) = (equip_slot_name(slot), target(srv, eid)) else { return -1 };
        let args = match &it {
            Some(it) => match item_args(it) {
                Some(a) => a,
                None => return -1,
            },
            None => "minecraft:air".into(),
        };
        let (good, _) = console(srv, &format!("replaceitem entity {tg} {sn} {args}"));
        ok(good)
    })
    .unwrap();

    // ---------------------------------------------------------- 플레이어
    l.func_wrap(M, "players", |mut c: Caller<'_, SState>, p: i32, cap: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let v: Vec<i32> = srv.players.iter().filter(|q| q.joined).map(|q| q.eid).collect();
        let b: Vec<u8> = v.iter().take(cap.max(0) as usize).flat_map(|e| e.to_le_bytes()).collect();
        let Some((mem, _)) = mem_of(&mut c) else { return -1 };
        if !put(mem, p, &b) {
            return -1;
        }
        v.len() as i32
    })
    .unwrap();
    l.func_wrap(M, "name", |mut c: Caller<'_, SState>, eid: i32, p: i32, cap: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let Some(i) = pidx(srv, eid) else { return -1 };
        let n = srv.players[i].name.clone();
        out(&mut c, p, cap, n.as_bytes())
    })
    .unwrap();
    l.func_wrap(M, "by_name", |mut c: Caller<'_, SState>, p: i32, n: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let Some(name) = read_str(&mut c, p, n, 64) else { return -1 };
        srv.players.iter().find(|q| q.joined && q.name.eq_ignore_ascii_case(&name)).map(|q| q.eid).unwrap_or(-1)
    })
    .unwrap();
    // 48바이트 LE: 체력 f32 · 배고픔 i32 · 포만감 f32 · 레벨 i32 · 막대 f32 · 총 경험치 i32 · 게임 모드 i32 · 든 칸 i32 · op 단계 i32(-1 아님) · 차원 i32 · 0 · 0
    l.func_wrap(M, "player", |mut c: Caller<'_, SState>, eid: i32, p: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let Some(i) = pidx(srv, eid) else { return -1 };
        let q = &srv.players[i];
        let mut b = Vec::with_capacity(48);
        b.extend_from_slice(&q.health.to_le_bytes());
        b.extend_from_slice(&q.food.to_le_bytes());
        b.extend_from_slice(&q.saturation.to_le_bytes());
        b.extend_from_slice(&q.xp_level.to_le_bytes());
        b.extend_from_slice(&q.xp_bar.to_le_bytes());
        b.extend_from_slice(&q.xp_total.to_le_bytes());
        b.extend_from_slice(&q.mode.to_le_bytes());
        b.extend_from_slice(&(q.inv.held as i32).to_le_bytes());
        b.extend_from_slice(&crate::cmd_perm::op_level(srv, i).to_le_bytes());
        b.extend_from_slice(&srv.world.dim.to_le_bytes());
        b.extend_from_slice(&[0u8; 8]);
        if out(&mut c, p, 48, &b) == 48 {
            0
        } else {
            -1
        }
    })
    .unwrap();
    // 창 0 칸 (1..44, -1 = 든 칸) 아이템 NBT, 빈칸 0
    l.func_wrap(M, "slot_get", |mut c: Caller<'_, SState>, eid: i32, slot: i32, p: i32, cap: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let Some(i) = pidx(srv, eid) else { return -1 };
        let Some(s) = inv_slot(srv, i, slot) else { return -1 };
        let b = item_out(srv.players[i].inv.slot(s));
        out(&mut c, p, cap, &b)
    })
    .unwrap();
    // 칸 바꾸고 S2F (정품 Container.putStackInSlot + detectAndSendChanges 와 같은 결과)
    l.func_wrap(M, "slot_set", |mut c: Caller<'_, SState>, eid: i32, slot: i32, p: i32, n: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let Some(b) = read_bytes(&mut c, p, n, 64 << 10) else { return -1 };
        let Ok(it) = item_in(&b) else { return -1 };
        let Some(i) = pidx(srv, eid) else { return -1 };
        let Some(s) = inv_slot(srv, i, slot) else { return -1 };
        let Some(dst) = srv.players[i].inv.slot_mut(s) else { return -1 };
        *dst = it;
        srv.send_slot(i, s as i16);
        crate::server::sync_equipment(srv, i);
        0
    })
    .unwrap();
    // /xp n 이름 (정품 CommandXP z — n < 0 이면 레벨 쪽은 /xp nL)
    l.func_wrap(M, "xp_add", |mut c: Caller<'_, SState>, eid: i32, points: i32, levels: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let Some(i) = pidx(srv, eid) else { return -1 };
        if points > 0 {
            crate::xp::add_xp(srv, i, points);
        }
        if levels > 0 {
            crate::xp::add_levels(srv, i, levels);
        } else if levels < 0 {
            crate::xp::remove_levels(srv, i, -levels);
        }
        srv.send_xp(i);
        0
    })
    .unwrap();
    l.func_wrap(M, "food", |mut c: Caller<'_, SState>, eid: i32, food: i32, sat: f32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let Some(i) = pidx(srv, eid) else { return -1 };
        if !sat.is_finite() {
            return -1;
        }
        let f = food.clamp(0, 20);
        srv.players[i].food = f;
        srv.players[i].saturation = sat.clamp(0.0, f as f32);
        srv.send_health(i);
        0
    })
    .unwrap();
    // lf.a(WorldSettings.GameType) setGameType (0..3)
    l.func_wrap(M, "gamemode", |mut c: Caller<'_, SState>, eid: i32, mode: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let Some(i) = pidx(srv, eid) else { return -1 };
        if !(0..=3).contains(&mode) {
            return -1;
        }
        srv.set_mode(i, mode);
        0
    })
    .unwrap();
    // S02 채팅 (JSON). eid -1 = 모두 (이 차원)
    l.func_wrap(M, "chat", |mut c: Caller<'_, SState>, eid: i32, p: i32, n: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let Some(j) = read_str(&mut c, p, n, 32767).filter(|j| serde_json::from_str::<serde_json::Value>(j).is_ok()) else { return -1 };
        if eid == -1 {
            srv.chat_all_json(&j);
            return 0;
        }
        let Some(i) = pidx(srv, eid) else { return -1 };
        crate::cmd::send_json(srv, i, &j);
        0
    })
    .unwrap();
    // S02 위치 2 (핫바 위 글, 정품 ChatComponent 를 legacy 글로 보이는 자리)
    l.func_wrap(M, "actionbar", |mut c: Caller<'_, SState>, eid: i32, p: i32, n: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let Some(j) = read_str(&mut c, p, n, 32767).filter(|j| serde_json::from_str::<serde_json::Value>(j).is_ok()) else { return -1 };
        let mut o = Out::id(0x02);
        o.string(&j).u8(2);
        match eid {
            -1 => srv.broadcast(o),
            _ => match pidx(srv, eid) {
                Some(i) => srv.players[i].conn.send(o),
                None => return -1,
            },
        }
        0
    })
    .unwrap();
    // S45 제목: 0 제목 1 부제 (JSON) · 3 지우기 4 처음으로 — 시간은 title_times
    l.func_wrap(M, "title", |mut c: Caller<'_, SState>, eid: i32, action: i32, p: i32, n: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        if !matches!(action, 0 | 1 | 3 | 4) {
            return -1;
        }
        let j = if action <= 1 {
            match read_str(&mut c, p, n, 32767).filter(|j| serde_json::from_str::<serde_json::Value>(j).is_ok()) {
                Some(j) => Some(j),
                None => return -1,
            }
        } else {
            None
        };
        let mut o = Out::id(0x45);
        o.varint(action);
        if let Some(j) = &j {
            o.string(j);
        }
        match eid {
            -1 => srv.broadcast(o),
            _ => match pidx(srv, eid) {
                Some(i) => srv.players[i].conn.send(o),
                None => return -1,
            },
        }
        0
    })
    .unwrap();
    l.func_wrap(M, "title_times", |mut c: Caller<'_, SState>, eid: i32, fade_in: i32, stay: i32, fade_out: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let mut o = Out::id(0x45);
        o.varint(2).i32(fade_in).i32(stay).i32(fade_out);
        match eid {
            -1 => srv.broadcast(o),
            _ => match pidx(srv, eid) {
                Some(i) => srv.players[i].conn.send(o),
                None => return -1,
            },
        }
        0
    })
    .unwrap();
    // 점수: op 0 넣기 1 더하기 (aum.c — S3C) 2 읽기 (돌려주는 값, 없으면 -1). 목표가 있어야
    l.func_wrap(M, "score", |mut c: Caller<'_, SState>, op: i32, ol: i32, np: i32, nl: i32, value: i32, mode: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let (Some(obj), Some(name)) = (read_str(&mut c, op, ol, 16), read_str(&mut c, np, nl, 40)) else { return -1 };
        if !srv.scoreboard.objectives.iter().any(|o| o.name == obj) || name.is_empty() {
            return -1;
        }
        match mode {
            0 => crate::scoreboard::set_value(srv, &name, &obj, value),
            1 => crate::scoreboard::bump(srv, &name, &obj, value),
            2 => return srv.scoreboard.scores.iter().find(|s| s.player == name && s.objective == obj).map(|s| s.value).unwrap_or(-1),
            _ => return -1,
        }
        0
    })
    .unwrap();
    // /scoreboard teams join|leave 팀 이름 (정품 CommandScoreboard bk)
    l.func_wrap(M, "team", |mut c: Caller<'_, SState>, tp: i32, tl: i32, np: i32, nl: i32, join: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let (Some(team), Some(name)) = (read_str(&mut c, tp, tl, 16), read_str(&mut c, np, nl, 40)) else { return -1 };
        let ok_name = |s: &str| !s.is_empty() && !s.contains(char::is_whitespace);
        if !ok_name(&name) || (join != 0 && !ok_name(&team)) {
            return -1;
        }
        let line = if join != 0 { format!("scoreboard teams join {team} {name}") } else { format!("scoreboard teams leave {name}") };
        let (good, _) = console(srv, &line);
        ok(good)
    })
    .unwrap();
    // op 단계 (-1 = op 아님) — cmd_perm::op_level (정품 lf.a(int, String) canCommandSenderUseCommand 가 보는 값)
    l.func_wrap(M, "op_level", |mut c: Caller<'_, SState>, eid: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        match pidx(srv, eid) {
            Some(i) => crate::cmd_perm::op_level(srv, i),
            None => -1,
        }
    })
    .unwrap();
    // /op 이름 · /deop 이름 (정품 CommandOp/CommandDeOp — ops.json)
    l.func_wrap(M, "op_set", |mut c: Caller<'_, SState>, eid: i32, on: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let Some(i) = pidx(srv, eid) else { return -1 };
        let name = srv.players[i].name.clone();
        let (good, _) = console(srv, &format!("{} {name}", if on != 0 { "op" } else { "deop" }));
        ok(good)
    })
    .unwrap();
    // 이 모드가 플레이어에 남기는 바이트 (playerdata `Gesshoku.<모드id>` ByteArray — 저장·다시 접속에도 남음)
    l.func_wrap(M, "pdata_get", |mut c: Caller<'_, SState>, eid: i32, p: i32, cap: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let id = c.data().id.clone();
        let Some(i) = pidx(srv, eid) else { return -1 };
        let b = srv.players[i].extra.compound("Gesshoku").and_then(|g| g.bytes(&id)).map(|b| b.to_vec()).unwrap_or_default();
        out(&mut c, p, cap, &b)
    })
    .unwrap();
    l.func_wrap(M, "pdata_set", |mut c: Caller<'_, SState>, eid: i32, p: i32, n: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let id = c.data().id.clone();
        let Some(b) = read_bytes(&mut c, p, n, PDATA_MAX) else { return -1 };
        let Some(i) = pidx(srv, eid) else { return -1 };
        let ex = &mut srv.players[i].extra;
        if !matches!(ex.get("Gesshoku"), Some(Tag::Compound(_))) {
            ex.set("Gesshoku", Tag::Compound(Compound::new()));
        }
        ex.compound_mut("Gesshoku").unwrap().set(&id, Tag::Bytes(b));
        0
    })
    .unwrap();

    // ---------------------------------------------------------- 마법 부여
    // 모드 마법 부여 이름 등록 (`모드id:이름`, 최대 단계) — mc_server_init 에서도. 이 모드 안 번호
    l.func_wrap(M, "ench_register", |mut c: Caller<'_, SState>, p: i32, n: i32, max: i32| -> i32 {
        let Some(name) = read_str(&mut c, p, n, 32).filter(|n| super::event::cmd_name_ok(n)) else { return -1 };
        let st = c.data_mut();
        let full = format!("{}:{name}", st.id);
        if let Some(k) = st.v6.enchs.iter().position(|(n, _)| *n == full) {
            return k as i32;
        }
        if st.v6.enchs.len() >= 64 || !(1..=255).contains(&max) {
            return -1;
        }
        st.v6.enchs.push((full, max));
        st.v6.enchs.len() as i32 - 1
    })
    .unwrap();
    // 칸(-1 든 칸, 창 0 번호)의 아이템에 붙이기: `minecraft:이름`/번호 = 정품 zx.a(aci,int) addEnchantment (/enchant 의 canApply 검사 없음),
    // `모드id:이름` = Gesshoku.Ench (등록한 이름만, v5 아이템 포함). 단계 0 = 모드 마법 부여 지우기. S2F
    l.func_wrap(M, "ench_add", |mut c: Caller<'_, SState>, eid: i32, slot: i32, p: i32, n: i32, lvl: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let Some(name) = read_str(&mut c, p, n, 64) else { return -1 };
        let Some(i) = pidx(srv, eid) else { return -1 };
        let Some(s) = inv_slot(srv, i, slot) else { return -1 };
        let custom = name.contains(':') && !name.starts_with("minecraft:");
        if custom {
            let Some(max) = c.data().v6.enchs.iter().find(|(n, _)| *n == name).map(|(_, m)| *m).or_else(|| super::srvevent::registered_ench(srv, &name)) else { return -1 };
            if !(0..=max).contains(&lvl) {
                return -1;
            }
        } else if !(1..=32767).contains(&lvl) {
            return -1;
        }
        let vid = if custom { None } else { vanilla_ench_id(&name) };
        if !custom && vid.is_none() {
            return -1;
        }
        let Some(Some(it)) = srv.players[i].inv.slot_mut(s) else { return -1 };
        match vid {
            Some(id) => crate::enchant::add(it, id, lvl),
            None => add_custom_ench(it, &name, lvl),
        }
        srv.send_slot(i, s as i16);
        crate::server::sync_equipment(srv, i);
        0
    })
    .unwrap();
    // 단계 읽기 (없으면 0). 정품 ack.a(int, zx) getEnchantmentLevel / 모드 이름은 Gesshoku.Ench
    l.func_wrap(M, "ench_level", |mut c: Caller<'_, SState>, eid: i32, slot: i32, p: i32, n: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let Some(name) = read_str(&mut c, p, n, 64) else { return -1 };
        let it = if let Some(i) = pidx(srv, eid) {
            let Some(s) = inv_slot(srv, i, slot) else { return -1 };
            srv.players[i].inv.slot(s).cloned()
        } else if let Some(i) = midx(srv, eid) {
            // 몹은 장비 번호 (0 손)
            if !(0..5).contains(&slot) {
                return -1;
            }
            srv.mobs.list[i].equipment[slot as usize].clone()
        } else {
            return -1;
        };
        if name.contains(':') && !name.starts_with("minecraft:") {
            custom_ench_level(it.as_ref(), &name)
        } else {
            match vanilla_ench_id(&name) {
                Some(id) => crate::enchant::level(it.as_ref(), id),
                None => -1,
            }
        }
    })
    .unwrap();

    // ---------------------------------------------------------- 세계
    l.func_wrap(M, "time", |mut c: Caller<'_, SState>| -> i64 {
        let Some(srv) = server(&mut c) else { return -1 };
        srv.level.day_time()
    })
    .unwrap();
    // /time set N (정품 CommandTime bo)
    l.func_wrap(M, "time_set", |mut c: Caller<'_, SState>, t: i64| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        if !(0..=i32::MAX as i64).contains(&t) {
            return -1;
        }
        ok(console(srv, &format!("time set {t}")).0)
    })
    .unwrap();
    // /weather clear|rain|thunder 초 (정품 CommandWeather by) — kind 0·1·2, 틱
    l.func_wrap(M, "weather", |mut c: Caller<'_, SState>, kind: i32, ticks: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let k = match kind {
            0 => "clear",
            1 => "rain",
            2 => "thunder",
            _ => return -1,
        };
        let secs = (ticks / 20).clamp(1, 1_000_000);
        ok(console(srv, &format!("weather {k} {secs}")).0)
    })
    .unwrap();
    l.func_wrap(M, "gamerule", |mut c: Caller<'_, SState>, np: i32, nl: i32, p: i32, cap: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let Some(name) = read_str(&mut c, np, nl, 64) else { return -1 };
        let has = srv.level.data.compound("GameRules").is_some_and(|r| r.has(&name)) || crate::level::DEFAULT_RULES.iter().any(|(n, _)| *n == name);
        if !has {
            return -1;
        }
        let v = srv.level.rule(&name);
        out(&mut c, p, cap, v.as_bytes())
    })
    .unwrap();
    // /gamerule 이름 값 (정품 CommandGameRule am)
    l.func_wrap(M, "gamerule_set", |mut c: Caller<'_, SState>, np: i32, nl: i32, vp: i32, vl: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let (Some(name), Some(v)) = (read_str(&mut c, np, nl, 64), read_str(&mut c, vp, vl, 256)) else { return -1 };
        if name.is_empty() || name.contains(char::is_whitespace) || v.contains('\n') {
            return -1;
        }
        ok(console(srv, &format!("gamerule {name} {v}")).0)
    })
    .unwrap();
    l.func_wrap(M, "spawn_get", |mut c: Caller<'_, SState>, p: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let (x, y, z) = srv.level.spawn();
        let b: Vec<u8> = [x, y, z].iter().flat_map(|v| v.to_le_bytes()).collect();
        if out(&mut c, p, 12, &b) == 12 {
            0
        } else {
            -1
        }
    })
    .unwrap();
    // /setworldspawn x y z (정품 CommandSetDefaultSpawnpoint bi)
    l.func_wrap(M, "spawn_set", |mut c: Caller<'_, SState>, x: i32, y: i32, z: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        ok(console(srv, &format!("setworldspawn {x} {y} {z}")).0)
    })
    .unwrap();
    // adm.a(null, x,y,z, 세기, 부수기) newExplosion — 정품 adi 길 (mob::explode). 이 폭발도 EXPLOSION 사건이 된다 (POST 만 — 모드 호출 안)
    l.func_wrap(M, "explode", |mut c: Caller<'_, SState>, x: f64, y: f64, z: f64, power: f32, grief: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        if !finite(&[x, y, z, power as f64]) || !(0.0..=16.0).contains(&power) || !srv.world.is_loaded((x.floor() as i32) >> 4, (z.floor() as i32) >> 4) {
            return -1;
        }
        crate::mob::explode::explode(srv, None, x, y, z, power, grief != 0).len() as i32
    })
    .unwrap();
    // S29 소리: eid -1 = 근처 모두 (mob::sound — 정품 adm.a(x,y,z, 이름, vol, pitch) playSoundEffect), 아니면 그 플레이어만
    l.func_wrap(M, "sound", |mut c: Caller<'_, SState>, eid: i32, np: i32, nl: i32, x: f64, y: f64, z: f64, vol: f32, pitch: f32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let Some(name) = read_str(&mut c, np, nl, 64).filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'.'))) else { return -1 };
        if !finite(&[x, y, z, vol as f64, pitch as f64]) {
            return -1;
        }
        let (vol, pitch) = (vol.clamp(0.0, 16.0), pitch.clamp(0.0, 4.0));
        if eid == -1 {
            crate::mob::sound(srv, &name, x, y, z, vol, pitch);
            return 0;
        }
        let Some(i) = pidx(srv, eid) else { return -1 };
        let mut o = Out::id(0x29);
        o.string(&name).i32((x * 8.0) as i32).i32((y * 8.0) as i32).i32((z * 8.0) as i32).f32(vol).u8((pitch * 63.0).clamp(0.0, 255.0) as u8);
        srv.players[i].conn.send(o);
        0
    })
    .unwrap();
    // S2A 입자 (0..41, 자료가 붙는 36..38 빼고): eid -1 = 거리² 256 안 모두 (long = 65536), 아니면 그 플레이어만
    l.func_wrap(
        M,
        "particle",
        |mut c: Caller<'_, SState>, eid: i32, id: i32, x: f32, y: f32, z: f32, dx: f32, dy: f32, dz: f32, speed: f32, count: i32, long: i32| -> i32 {
            let Some(srv) = server(&mut c) else { return -1 };
            if !(0..=41).contains(&id) || (36..=38).contains(&id) || !(0..=1000).contains(&count) || ![x, y, z, dx, dy, dz, speed].iter().all(|v| v.is_finite()) {
                return -1;
            }
            let mut o = Out::id(0x2A);
            o.i32(id).bool(long != 0).f32(x).f32(y).f32(z).f32(dx).f32(dy).f32(dz).f32(speed).i32(count);
            if eid != -1 {
                let Some(i) = pidx(srv, eid) else { return -1 };
                srv.players[i].conn.send(o);
                return 0;
            }
            let r2 = if long != 0 { 65536.0 } else { 256.0 };
            for p in srv.players.iter().filter(|p| p.joined) {
                let (ex, ey, ez) = (p.x - x as f64, p.y - y as f64, p.z - z as f64);
                if ex * ex + ey * ey + ez * ez <= r2 {
                    p.conn.send_raw(o.0.clone());
                }
            }
            0
        },
    )
    .unwrap();

    // ---------------------------------------------------------- 명령
    // 내 명령 등록 (`/이름`, 정품 이름과 겹치면 -1, perm = 필요한 op 단계 0..4). mc_server_init 에서도. 이 모드 안 번호 —
    // 실행·탭 완성은 CMD_RUN·CMD_COMPLETE 사건으로 이 모드에만 온다 (구독 필요 없음)
    l.func_wrap(M, "cmd_register", |mut c: Caller<'_, SState>, p: i32, n: i32, perm: i32| -> i32 {
        let Some(name) = read_str(&mut c, p, n, 32).filter(|n| super::event::cmd_name_ok(n)) else { return -1 };
        if super::event::vanilla_command(&name) || !(0..=4).contains(&perm) {
            return -1;
        }
        let st = c.data_mut();
        if let Some(k) = st.v6.cmds.iter().position(|(n, _)| *n == name) {
            st.v6.cmds[k].1 = perm;
            return k as i32;
        }
        if st.v6.cmds.len() >= super::event::CMDS_MAX {
            return -1;
        }
        st.v6.cmds.push((name, perm));
        st.v6.cmds.len() as i32 - 1
    })
    .unwrap();
    // 정품 명령 하나를 콘솔(op 4)로. 돌려주는 값: 성공 = 출력 길이, 실패 = -(길이) - 2 (-1 = 훅 밖). 출력 = 줄마다 평문 + '\n'
    l.func_wrap(M, "exec", |mut c: Caller<'_, SState>, p: i32, n: i32, op: i32, cap: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let Some(line) = read_str(&mut c, p, n, 32767).filter(|l| !l.contains('\n')) else { return -1 };
        let (good, lines) = console(srv, &line);
        let mut text = String::new();
        for l in &lines {
            text.push_str(&crate::cmd_tr::plain(l));
            text.push('\n');
        }
        text.truncate(EXEC_OUT_MAX);
        let len = out(&mut c, op, cap, text.as_bytes());
        if len < 0 {
            return -1;
        }
        if good {
            len
        } else {
            -len - 2
        }
    })
    .unwrap();
}
