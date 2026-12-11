//! mods v5 5단계 — 서버 전용 몹 import 모듈 `mc_srv_ent` (isrv 만 링크, 클라는 트랩). docs/lanes/mods-v5.md §14 표.
//!
//! 훅(`mc_ent_hook`·`mc_block_hook`)과 `mc_server_tick` 안에서만 서버를 본다 (밖이면 -1). 몹을 움직이는 함수(길·이동·시선·점프·대상·
//! 공격·데이터)는 **이 모드가 등록한 몹**에만 된다 — 정품 몹이나 남의 모드 몹은 못 조종한다. 읽기(`info`·`can_see`)는 아무 엔티티나.
//! 길찾기·시야·이동 도우미는 isrv 몹 코드(`mob::ai` 의 Mob 도우미·`mob::path`)를 그대로 부른다 — 정품 몹과 같은 코드다.

use super::run::{mem_of, slice, SState};
use crate::mob::{Extra, Mob};
use crate::server::Server;
use wasmtime::{Caller, Linker};

const M: &str = super::MOD_SRV_ENT;

fn server<'a>(c: &mut Caller<'_, SState>) -> Option<&'a mut Server> {
    let p = c.data().srv;
    if p == 0 {
        return None;
    }
    // 안전: v5/logic.rs·v5/ent.rs 가 &mut Server 에서 얻은 주소를 훅 호출 동안만 두고, 그동안 바깥은 서버를 만지지 않는다
    Some(unsafe { &mut *(p as *mut Server) })
}

/// 이 모드(`id`)가 등록한 살아 있는 몹인가
fn mine(m: &Mob, id: &str) -> bool {
    !m.removed && matches!(&m.x, Extra::V5(v) if v.def.name.split_once(':').is_some_and(|(a, _)| a == id))
}

/// 내 몹 하나를 세계 손잡이(Ctx)와 함께 고친다. 몹 목록을 잠시 떼어 둔다 (living::tick_mobs 와 같은 방법)
fn with_mine<R>(srv: &mut Server, id: &str, eid: i32, f: impl FnOnce(&mut Mob, &crate::mob::Ctx) -> R) -> Option<R> {
    let i = srv.mobs.list.iter().position(|m| m.eid == eid && mine(m, id))?;
    let ents = crate::mob::living::snapshot(srv);
    let mut list = std::mem::take(&mut srv.mobs.list);
    let r = {
        let c = crate::mob::living::ctx(srv, &ents);
        f(&mut list[i], &c)
    };
    list.append(&mut srv.mobs.list);
    srv.mobs.list = list;
    Some(r)
}

/// ---- engfix ---- `se::set_target`: 정품 ps.d(pr) EntityLiving.setAttackTarget — 내 모드 몹뿐 아니라 **정품 몹**(좀비·스켈레톤…, v5 가 아닌 것)도.
/// 다른 모드의 몹은 그대로 거절 (-1). 정품 몹이면 대상은 -1(비움) 이거나 살아 있는 플레이어·몹이어야 한다 (정품은 pr 만 받는다 — 자기 자신은 -1)
pub(crate) fn set_target_of(srv: &mut Server, id: &str, eid: i32, target: i32) -> i32 {
    let t = (target >= 0).then_some(target);
    if let Some(r) = with_mine(srv, id, eid, |m, _| {
        m.set_target(t);
        0
    }) {
        return r;
    }
    // 정품 몹 갈래: 대상 검사 (내 몹 갈래는 예전 그대로 — 검사 없음)
    if target == eid || target >= 0 && !(srv.players.iter().any(|p| p.joined && !p.dead && p.eid == target) || srv.mobs.list.iter().any(|m| m.eid == target && m.alive())) {
        return -1;
    }
    match srv.mobs.list.iter_mut().find(|m| m.eid == eid && m.alive() && !matches!(m.x, Extra::V5(_))) {
        Some(m) => {
            m.set_target(t);
            0
        }
        None => -1,
    }
}

/// ---- engfix ---- 정품 몹에 붙인 모드 데이터의 NBT 자리: 몹 NBT `EkliseModData` 묶음 안 `<모드id>` 바이트 배열.
/// 몹의 nbt_extra 에 들어가 청크 저장·불러오기로 그대로 왕복한다 (mob/store.rs — 모르는 칸 보존). 포지 getPersistentData 자리
pub const VANILLA_DATA_KEY: &str = "EkliseModData";

/// `se::data_get`: 내 모드 몹 = 정의 데이터, 정품 몹(v5 아님) = 내 모드 이름공간 바이트 (없으면 빈 것). 다른 모드 몹·없는 몹 = None
pub(crate) fn data_of(srv: &Server, id: &str, eid: i32) -> Option<Vec<u8>> {
    let m = srv.mobs.list.iter().find(|m| m.eid == eid && !m.removed)?;
    match &m.x {
        Extra::V5(v) => mine(m, id).then(|| v.data.clone()),
        _ => Some(match m.nbt_extra.compound(VANILLA_DATA_KEY).and_then(|c| c.get(id)) {
            Some(crate::nbt::Tag::Bytes(b)) => b.clone(),
            _ => Vec::new(),
        }),
    }
}

/// `se::data_set`: 내 모드 몹 = 정의 데이터를 바꿈, 정품 몹 = `EkliseModData.<내 모드id>` 만 바꿈 (빈 바이트 = 지움). 다른 모드 이름공간·몹은 못 건드림 (-1)
pub(crate) fn set_data_of(srv: &mut Server, id: &str, eid: i32, d: Vec<u8>) -> i32 {
    let Some(m) = srv.mobs.list.iter_mut().find(|m| m.eid == eid && !m.removed) else { return -1 };
    if let Extra::V5(_) = &m.x {
        if !mine(m, id) {
            return -1;
        }
        if let Extra::V5(v) = &mut m.x {
            v.data = d;
        }
        return 0;
    }
    if d.len() > super::ent::DATA_MAX || !super::valid_id(id) {
        return -1;
    }
    let mut c = m.nbt_extra.compound(VANILLA_DATA_KEY).cloned().unwrap_or_default();
    if d.is_empty() {
        c.remove(id);
    } else {
        c.set(id, crate::nbt::Tag::Bytes(d));
    }
    if c.0.is_empty() {
        m.nbt_extra.remove(VANILLA_DATA_KEY);
    } else {
        m.nbt_extra.set(VANILLA_DATA_KEY, crate::nbt::Tag::Compound(c));
    }
    0
}

fn finite(v: &[f64]) -> bool {
    v.iter().all(|x| x.is_finite())
}

pub fn link(l: &mut Linker<SState>) {
    use crate::v5::hosttrace::HostLink;
    // 내 몹 하나를 세계에 (mob::add — 다음 추적 때 운반 엔티티로 보임). spawn 훅은 다음 틱 앞에. eid 또는 -1
    l.host(M, "spawn", |mut c: Caller<'_, SState>, np: i32, nl: i32, x: f64, y: f64, z: f64| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let Some((mem, st)) = mem_of(&mut c) else { return -1 };
        let Some(name) = slice(mem, np, nl).and_then(|b| std::str::from_utf8(b).ok()) else { return -1 };
        let full = format!("{}:{name}", st.id);
        if !finite(&[x, y, z]) || !(-64.0..320.0).contains(&y) || !srv.world.is_loaded((x.floor() as i32) >> 4, (z.floor() as i32) >> 4) {
            return -1;
        }
        let Some((num, def)) = super::ent::by_name(&full) else { return -1 };
        super::ent::spawn(srv, num, def, x, y, z)
    })
    .unwrap();
    // pk.J setDead (떨굼·경험치 없이 사라짐)
    l.host(M, "remove", |mut c: Caller<'_, SState>, eid: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let id = c.data().id.clone();
        match srv.mobs.list.iter_mut().find(|m| m.eid == eid && mine(m, &id)) {
            Some(m) => {
                m.removed = true;
                0
            }
            None => -1,
        }
    })
    .unwrap();
    // 64바이트 LE: 0 종류 i32 (1 플레이어 2 몹 3 그 밖) · 4 내 엔티티 순번 i32 (내 모드 몹이 아니면 -1) · 8/16/24 x·y·z f64 ·
    // 32 yaw · 36 pitch · 40 체력 · 44 최대 체력 · 48 너비 · 52 높이 (f32) · 56 깃발 u32 (1 땅 2 물 4 살아 있음 8 크리에이티브/관전) · 60 hurtTime i32
    l.host(M, "info", |mut c: Caller<'_, SState>, eid: i32, p: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let id = c.data().id.clone();
        let mut out = [0u8; 64];
        let put_f64 = |o: &mut [u8; 64], at: usize, v: f64| o[at..at + 8].copy_from_slice(&v.to_le_bytes());
        let put_f32 = |o: &mut [u8; 64], at: usize, v: f32| o[at..at + 4].copy_from_slice(&v.to_le_bytes());
        let put_i32 = |o: &mut [u8; 64], at: usize, v: i32| o[at..at + 4].copy_from_slice(&v.to_le_bytes());
        if let Some(q) = srv.players.iter().find(|q| q.joined && q.eid == eid) {
            put_i32(&mut out, 0, 1);
            put_i32(&mut out, 4, -1);
            put_f64(&mut out, 8, q.x);
            put_f64(&mut out, 16, q.y);
            put_f64(&mut out, 24, q.z);
            put_f32(&mut out, 32, q.yaw);
            put_f32(&mut out, 36, q.pitch);
            put_f32(&mut out, 40, q.health);
            put_f32(&mut out, 44, 20.0);
            put_f32(&mut out, 48, 0.6);
            put_f32(&mut out, 52, 1.8);
            let e = crate::mob::player_ent(q);
            let flags = (q.on_ground as u32) | if !q.dead { 4 } else { 0 } | if e.invulnerable { 8 } else { 0 };
            put_i32(&mut out, 56, flags as i32);
            put_i32(&mut out, 60, q.hurt_time);
        } else if let Some(m) = srv.mobs.list.iter().find(|m| m.eid == eid && !m.removed) {
            put_i32(&mut out, 0, 2);
            let local = match &m.x {
                Extra::V5(v) if mine(m, &id) => srv.v5.as_ref().and_then(|s| s.owner.get(&v.num)).map(|(_, l)| *l).unwrap_or(-1),
                _ => -1,
            };
            put_i32(&mut out, 4, local);
            put_f64(&mut out, 8, m.b.pos.x);
            put_f64(&mut out, 16, m.b.pos.y);
            put_f64(&mut out, 24, m.b.pos.z);
            put_f32(&mut out, 32, m.yaw);
            put_f32(&mut out, 36, m.pitch);
            put_f32(&mut out, 40, m.health);
            put_f32(&mut out, 44, m.max_health());
            put_f32(&mut out, 48, m.b.width);
            put_f32(&mut out, 52, m.b.height);
            let flags = (m.b.on_ground as u32) | (m.b.in_water as u32) << 1 | (m.alive() as u32) << 2;
            put_i32(&mut out, 56, flags as i32);
            put_i32(&mut out, 60, m.hurt_time);
        } else if let Some(e) = srv.entities.iter().find(|e| e.eid == eid && !e.removed) {
            put_i32(&mut out, 0, 3);
            put_i32(&mut out, 4, -1);
            put_f64(&mut out, 8, e.x);
            put_f64(&mut out, 16, e.y);
            put_f64(&mut out, 24, e.z);
        } else {
            return -1;
        }
        let Some((mem, _)) = mem_of(&mut c) else { return -1 };
        let p = p as u32 as usize;
        let Some(dst) = p.checked_add(64).and_then(|e| mem.get_mut(p..e)) else { return -1 };
        dst.copy_from_slice(&out);
        0
    })
    .unwrap();
    // sw.a(double,double,double,double) tryMoveToXYZ — 길을 찾았으면 1, 못 찾으면 0 (속도는 이동 속도 속성에 곱하는 배수)
    l.host(M, "nav_to", |mut c: Caller<'_, SState>, eid: i32, x: f64, y: f64, z: f64, speed: f64| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let id = c.data().id.clone();
        if !finite(&[x, y, z, speed]) || !(0.0..=10.0).contains(&speed) {
            return -1;
        }
        with_mine(srv, &id, eid, |m, cx| m.move_to(cx, x, y, z, speed) as i32).unwrap_or(-1)
    })
    .unwrap();
    // sw.a(pk, double) tryMoveToEntityLiving
    l.host(M, "nav_to_entity", |mut c: Caller<'_, SState>, eid: i32, target: i32, speed: f64| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let id = c.data().id.clone();
        if !speed.is_finite() || !(0.0..=10.0).contains(&speed) {
            return -1;
        }
        with_mine(srv, &id, eid, |m, cx| match cx.ent(target).cloned() {
            Some(t) => m.move_to_ent(cx, &t, speed) as i32,
            None => 0,
        })
        .unwrap_or(-1)
    })
    .unwrap();
    // sw.n clearPathEntity
    l.host(M, "nav_stop", |mut c: Caller<'_, SState>, eid: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let id = c.data().id.clone();
        with_mine(srv, &id, eid, |m, _| {
            m.nav.clear();
            0
        })
        .unwrap_or(-1)
    })
    .unwrap();
    // sw.m noPath — 1 = 갈 길이 없음(다 왔거나 막힘)
    l.host(M, "nav_idle", |mut c: Caller<'_, SState>, eid: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let id = c.data().id.clone();
        with_mine(srv, &id, eid, |m, _| m.nav.no_path() as i32).unwrap_or(-1)
    })
    .unwrap();
    // qq.a(double,double,double,double) EntityMoveHelper.setMoveTo — 길 없이 그 점으로 (다음 틱 이동 도우미)
    l.host(M, "move_to", |mut c: Caller<'_, SState>, eid: i32, x: f64, y: f64, z: f64, speed: f64| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let id = c.data().id.clone();
        if !finite(&[x, y, z, speed]) || !(0.0..=10.0).contains(&speed) {
            return -1;
        }
        with_mine(srv, &id, eid, |m, _| {
            m.mv = crate::mob::MoveHelper { x, y, z, speed, active: true };
            0
        })
        .unwrap_or(-1)
    })
    .unwrap();
    // qp.a(double,double,double,float,float) EntityLookHelper.setLookPosition
    l.host(M, "look_at", |mut c: Caller<'_, SState>, eid: i32, x: f64, y: f64, z: f64, dyaw: f32, dpitch: f32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let id = c.data().id.clone();
        if !finite(&[x, y, z, dyaw as f64, dpitch as f64]) {
            return -1;
        }
        with_mine(srv, &id, eid, |m, _| {
            m.look_at_pos(x, y, z, dyaw.clamp(0.0, 180.0), dpitch.clamp(0.0, 180.0));
            0
        })
        .unwrap_or(-1)
    })
    .unwrap();
    // qo.a EntityJumpHelper.setJumping (이번 틱 끝 isJumping)
    l.host(M, "jump", |mut c: Caller<'_, SState>, eid: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let id = c.data().id.clone();
        with_mine(srv, &id, eid, |m, _| {
            m.jump_pending = true;
            0
        })
        .unwrap_or(-1)
    })
    .unwrap();
    // ta.a EntitySenses.canSee → pr.t(pk) canEntityBeSeen (눈 → 눈 블록 광선, 틱마다 비우는 기억)
    l.host(M, "can_see", |mut c: Caller<'_, SState>, eid: i32, target: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let id = c.data().id.clone();
        with_mine(srv, &id, eid, |m, cx| match cx.ent(target).cloned() {
            Some(t) => m.can_see(cx, &t) as i32,
            None => -1,
        })
        .unwrap_or(-1)
    })
    .unwrap();
    // adm.a(pk, double) getClosestPlayerToEntity (살아 있는, 크리에이티브·관전 아닌 플레이어 — 정품 EntityAINearestAttackableTarget 쪽 거름)
    l.host(M, "nearest_player", |mut c: Caller<'_, SState>, eid: i32, range: f64| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let id = c.data().id.clone();
        if !range.is_finite() {
            return -1;
        }
        with_mine(srv, &id, eid, |m, cx| {
            let mut best: Option<(i32, f64)> = None;
            for e in cx.ents.iter().filter(|e| e.player && e.alive && !e.invulnerable) {
                let d = crate::mob::dist_sq(e.pos, m.b.pos);
                if (range < 0.0 || d < range * range) && best.is_none_or(|(_, b)| d < b) {
                    best = Some((e.eid, d));
                }
            }
            best.map(|(e, _)| e).unwrap_or(-1)
        })
        .unwrap_or(-1)
    })
    .unwrap();
    // ps.u getAttackTarget (-1 없음)
    l.host(M, "target", |mut c: Caller<'_, SState>, eid: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let id = c.data().id.clone();
        with_mine(srv, &id, eid, |m, _| m.attack_target.unwrap_or(-1)).unwrap_or(-1)
    })
    .unwrap();
    // ps.d(pr) setAttackTarget (-1 = 비움) — 내 몹 + 정품 몹 ([`set_target_of`])
    l.host(M, "set_target", |mut c: Caller<'_, SState>, eid: i32, target: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let id = c.data().id.clone();
        set_target_of(srv, &id, eid, target)
    })
    .unwrap();
    // vv.r(pk) attackEntityAsMob: 공격력 속성(정의 attack + 효과) 그대로 — 근접 작업(rl)이 부르는 것과 같은 Fx::Attack
    // 거리 검사는 하지 않는다 (정품도 부르는 쪽 작업이 거리를 본다). 대상이 없으면 -1
    l.host(M, "attack", |mut c: Caller<'_, SState>, eid: i32, target: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let id = c.data().id.clone();
        let ok = srv.players.iter().any(|p| p.joined && p.eid == target) || srv.mobs.list.iter().any(|m| m.eid == target && m.alive());
        if !ok || target == eid {
            return -1;
        }
        let Some(dmg) = srv.mobs.list.iter().find(|m| m.eid == eid && mine(m, &id) && m.alive()).map(|m| crate::mob::effects::attack(m, m.attrs.attack) as f32) else { return -1 };
        crate::mob::living::apply(srv, vec![crate::mob::Fx::Attack { by: eid, target, damage: dmg, knock: 0, fire: 0 }]);
        0
    })
    .unwrap();
    // S0B 팔 휘두르기 (정품 pr.bw swingItem 의 서버 쪽 — 지켜보는 사람에게 동작 0)
    l.host(M, "swing", |mut c: Caller<'_, SState>, eid: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let id = c.data().id.clone();
        if !srv.mobs.list.iter().any(|m| m.eid == eid && mine(m, &id)) {
            return -1;
        }
        crate::mob::living::apply(srv, vec![crate::mob::Fx::Animation { eid, anim: 0 }]);
        0
    })
    .unwrap();
    // 모드 바이트 (저장 D, 4 KiB): 돌려주는 값 = 전체 길이
    // 몹 데이터 — 내 몹 = 정의 데이터, ---- engfix ---- 정품 몹 = NBT `EkliseModData.<모드id>` (data_of)
    l.host(M, "data_get", |mut c: Caller<'_, SState>, eid: i32, p: i32, cap: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let id = c.data().id.clone();
        let Some(d) = data_of(srv, &id, eid) else { return -1 };
        let Some((mem, _)) = mem_of(&mut c) else { return -1 };
        let (p, cap) = (p as u32 as usize, cap as u32 as usize);
        let n = d.len().min(cap);
        let Some(dst) = p.checked_add(n).and_then(|e| mem.get_mut(p..e)) else { return -1 };
        dst.copy_from_slice(&d[..n]);
        d.len() as i32
    })
    .unwrap();
    l.host(M, "data_set", |mut c: Caller<'_, SState>, eid: i32, p: i32, n: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let Some((mem, st)) = mem_of(&mut c) else { return -1 };
        let id = st.id.clone();
        let Some(d) = slice(mem, p, n).filter(|d| d.len() <= super::ent::DATA_MAX).map(|d| d.to_vec()) else { return -1 };
        set_data_of(srv, &id, eid, d)
    })
    .unwrap();
    // pr.h(float) heal
    l.host(M, "heal", |mut c: Caller<'_, SState>, eid: i32, amount: f32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let id = c.data().id.clone();
        if !amount.is_finite() || amount < 0.0 {
            return -1;
        }
        with_mine(srv, &id, eid, |m, _| {
            crate::mob::living::heal(m, amount);
            0
        })
        .unwrap_or(-1)
    })
    .unwrap();
    // tc.a(py, int, int) RandomPositionGenerator.findRandomTarget (EntityAIWander 가 쓰는 것) → ptr 에 x·y·z f64 LE. 못 찾으면 0, 찾으면 1
    l.host(M, "random_pos", |mut c: Caller<'_, SState>, eid: i32, xz: i32, y: i32, p: i32| -> i32 {
        let Some(srv) = server(&mut c) else { return -1 };
        let id = c.data().id.clone();
        if !(1..=64).contains(&xz) || !(0..=32).contains(&y) {
            return -1;
        }
        let Some(found) = with_mine(srv, &id, eid, |m, cx| crate::mob::ai::random_target(m, cx, xz, y, None)) else { return -1 };
        let Some(v) = found else { return 0 };
        let Some((mem, _)) = mem_of(&mut c) else { return -1 };
        let p = p as u32 as usize;
        let Some(dst) = p.checked_add(24).and_then(|e| mem.get_mut(p..e)) else { return -1 };
        dst[0..8].copy_from_slice(&v.x.to_le_bytes());
        dst[8..16].copy_from_slice(&v.y.to_le_bytes());
        dst[16..24].copy_from_slice(&v.z.to_le_bytes());
        1
    })
    .unwrap();
}
