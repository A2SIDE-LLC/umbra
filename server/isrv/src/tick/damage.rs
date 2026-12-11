//! 때리기·피해·죽음·부활 (lm.a(in) C02 · wn.f(pk) attackTargetEntityWithCurrentItem · pr.a(ow,float) · lf.a(ow) onDeath · lm C16)

use super::*;

pub fn use_entity(srv: &mut Server, i: usize, target: i32, action: i32) {
    // lm.a(in) 627-653: 보이면 거리² < 36, 막히면 < 9 일 때만. 아이템·구슬·화살·자기 자신을 때리면 킥 (reach.rs)
    if !crate::reach::allow(srv, i, target, action) {
        return;
    }
    // ---- mods v6 서버 ---- INTERACT_ENTITY PRE (0 쓰기 1 때리기): 막으면 정품 lm.a(in) 이 거리로 거절할 때처럼 아무것도 안 함
    if crate::v5::event::wants(srv, crate::v5::event::kind::INTERACT_ENTITY, crate::v5::event::PRE) {
        let eid = srv.players[i].eid;
        let ev = crate::v5::event::Event::pre(crate::v5::event::kind::INTERACT_ENTITY, vec![eid as f64, target as f64, action as f64]);
        if crate::v5::event::pre(srv, ev).0 {
            return;
        }
    }
    use_entity_vanilla(srv, i, target, action);
    // ---- v7a ---- INTERACT_ENTITY POST: 정품 처리 뒤 (v6 문서 표에 있는 사건인데 POST 를 쏘는 자리가 없었다 — RTM 우클릭 타기가 안 된 원인)
    if crate::v5::event::wants(srv, crate::v5::event::kind::INTERACT_ENTITY, crate::v5::event::POST) {
        let eid = srv.players[i].eid;
        crate::v5::event::fire(srv, crate::v5::event::Event::post(crate::v5::event::kind::INTERACT_ENTITY, vec![eid as f64, target as f64, action as f64]));
    }
}

/// lm.a(in) INTERACT_AT (C02 action 2): 거리·시야 검사 → 갑옷 거치대 pk.a(wn, aui).
/// ---- v7a ---- v6 사건표의 INTERACT_ENTITY 는 action 2(쓰기-자리)도 포함한다 — 예전엔 이 갈래가 사건을 건너뛰어
/// 모드 몹(운반 엔티티 = 거치대 78, 클라는 이것만 보냄)을 우클릭해도 모드가 몰랐다 (RTM 우클릭 타기가 안 된 원인)
pub fn use_entity_at(srv: &mut Server, i: usize, target: i32, hy: f32) {
    if !crate::reach::allow(srv, i, target, 2) {
        return;
    }
    let ev_nums = |srv: &Server| vec![srv.players[i].eid as f64, target as f64, 2.0];
    if crate::v5::event::wants(srv, crate::v5::event::kind::INTERACT_ENTITY, crate::v5::event::PRE) {
        let ev = crate::v5::event::Event::pre(crate::v5::event::kind::INTERACT_ENTITY, ev_nums(srv));
        if crate::v5::event::pre(srv, ev).0 {
            return;
        }
    }
    crate::armorstand::interact_at(srv, i, target, hy);
    if crate::v5::event::wants(srv, crate::v5::event::kind::INTERACT_ENTITY, crate::v5::event::POST) {
        crate::v5::event::fire(srv, crate::v5::event::Event::post(crate::v5::event::kind::INTERACT_ENTITY, ev_nums(srv)));
    }
}

/// ---- postfx ---- lf.C()/e(pk): 관전 카메라 대상 엔티티의 현재 위치 (살아 있는 몹·플레이어)
pub fn spectate_pos(srv: &Server, eid: i32) -> Option<(f64, f64, f64)> {
    if let Some(m) = srv.mobs.list.iter().find(|m| m.eid == eid && m.alive()) {
        return Some((m.b.pos.x, m.b.pos.y, m.b.pos.z));
    }
    if let Some(p) = srv.players.iter().find(|p| p.eid == eid && p.joined && !p.dead) {
        return Some((p.x, p.y, p.z));
    }
    None
}

/// ---- postfx ---- lf.e(pk) setSpectatingEntity → S43 Camera (hh)
pub fn set_spectating(srv: &mut Server, i: usize, target: Option<i32>) {
    let cur = srv.players[i].spectating;
    let next = target.filter(|&eid| eid != srv.players[i].eid);
    if cur == next {
        return;
    }
    let pos = next.and_then(|eid| spectate_pos(srv, eid));
    let eid = next.unwrap_or(srv.players[i].eid);
    srv.players[i].spectating = next;
    let mut o = Out::id(0x43);
    o.varint(eid);
    srv.players[i].conn.send(o);
    if let Some((x, y, z)) = pos {
        srv.players[i].x = x;
        srv.players[i].y = y;
        srv.players[i].z = z;
    }
}

/// lm.a(in) 의 정품 갈래 (탈것·걸개·거치대·엔드·화염구·몹·플레이어 때리기)
pub(super) fn use_entity_vanilla(srv: &mut Server, i: usize, target: i32, action: i32) {
    // ---- postfx ---- lf.f(pk) attackTargetEntityWithCurrentItem: 관전 모드에서 왼쪽 클릭(action 1)은 setSpectatingEntity → S43 Camera
    if action == 1 && srv.players[i].spectator() {
        if target != srv.players[i].eid && spectate_pos(srv, target).is_some() {
            set_spectating(srv, i, Some(target));
        }
        return;
    }
    if crate::vehicle::use_entity(srv, i, target, action) || crate::hanging::use_entity(srv, i, target, action) || crate::armorstand::use_entity(srv, i, target, action) {
        return;
    }
    if crate::end::use_entity(srv, i, target, action) || crate::fireball::use_entity(srv, i, target, action) {
        return;
    }
    if crate::mob::use_entity(srv, i, target, action) {
        return;
    }
    // 1 = 때리기 (다른 플레이어). 정품 wn.f(pk) attackTargetEntityWithCurrentItem 의 기본 피해만
    if action != 1 || srv.players[i].spectator() {
        return;
    }
    let Some(t) = srv.players.iter().position(|p| p.eid == target) else { return };
    if t == i || srv.players[t].dead {
        return;
    }
    player_attack_player(srv, i, t);
}

/// wn.f(pk) attackTargetEntityWithCurrentItem — 대상이 플레이어(lf)일 때 줄 순서 그대로
pub(super) fn player_attack_player(srv: &mut Server, i: usize, t: usize) {
    // ---- s1122 ---- 1.12.2 서버: aed.f(vg) 1.9 전투 (v1122/combat.rs)
    if crate::v1122::combat::on(srv) {
        return crate::v1122::combat::attack_player(srv, i, t);
    }
    let held = srv.players[i].inv.held_item().cloned();
    // ☃ = 공격 속성, ☃xx = ack.a(zx, pw) 날카로움(플레이어는 pw.a 보통), ☃x = ack.a(pr) 밀치기 + 달리기 1
    let mut f = crate::items::player_attack_damage(srv, i, held.as_ref());
    let ench = crate::enchant::damage_bonus(held.as_ref(), false, false);
    let mut k = crate::enchant::level(held.as_ref(), 19);
    if srv.players[i].sprinting {
        k += 1;
    }
    if !(f > 0.0 || ench > 0.0) {
        return;
    }
    // 치명: O > 0 && !C(땅) && !k_(사다리) && !V(물) && !실명(pe.q) && m == null(안 탐)
    let crit = {
        let p = &srv.players[i];
        let feet = srv.world.get(p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32) >> 4;
        // V() = pk.Y inWater — 지난 이동 패킷의 W() handleWaterMovement 결과 (상자 위·아래 0.4 줄인 칸이 물, player_phys)
        let water = p.in_water;
        let ladder = matches!(feet, 65 | 106);
        let blind = crate::potion::active(srv, i).iter().any(|e| e.id == 15);
        p.fall > 0.0 && !p.on_ground && !ladder && !water && !blind && p.vehicle.is_none()
    };
    if crit && f > 0.0 {
        f *= 1.5;
    }
    f += ench;
    // 발화: ack.b(pr) — 대상이 안 타고 있으면 일단 1 (e(1)), 실패하면 끔
    let fire = crate::enchant::level(held.as_ref(), 20);
    let mut lit = false;
    if fire > 0 && srv.players[t].fire <= 0 {
        lit = true;
        srv.players[t].fire = 20;
    }
    // ox("player", 때린 쪽).b(pr): 손 아이템이 이름 붙은 것이면 death.attack.player.item (PVP-DIFF 15)
    let json = crate::death_msg::json("player", &serde_json::to_string(&srv.players[t].name).unwrap(), &serde_json::to_string(&srv.players[i].name).unwrap(), held.as_ref());
    // lf.a(ow, float): pvp 꺼짐·같은 팀 friendlyFire 꺼짐이면 피해 없음 (wn.f 의 flag2 = false 갈래)
    let pe = srv.players[i].eid;
    let res = if crate::combat::can_attack_player(srv, t, i) {
        crate::v5::event::set_attacker(pe); // ---- mods v6 서버 ----
        hurt_ex(srv, t, f, &json, true)
    } else {
        None
    };
    let Some(flag) = res else {
        if lit {
            srv.players[t].fire = 0; // ☃.N() extinguish
        }
        return;
    };
    // wn.a(ow,float) 930: damageDealt / wn.b(pk,int): playerKills + 점수판 kill 기준
    srv.add_stat(i, "stat.damageDealt", (f * 10.0).round() as i32);
    // wn.f(pk) 903: 18 이상이면 overkill
    if f >= 18.0 {
        crate::achievement::trigger(srv, i, "overkill");
    }
    if srv.players[t].dead {
        srv.add_stat(i, "stat.playerKills", 1);
        let (kn, vn) = (srv.players[i].name.clone(), srv.players[t].name.clone());
        crate::scoreboard::on_kill(srv, &kn, &vn, true);
    }
    // 넉백: pr.a(ow,float) 안의 pr.a(pk, float, double, double) (flag 일 때만) + wn.f 의 ☃x 덤 (a 가 참이면 늘).
    // 맞기 전 서버 속도(player_phys) 의 절반에 더한다. G(velocityChanged)는 pr.ac() — 새 타격(flag)에서만 켜진다 (플레이어는
    // 넉백 저항 0 이라 늘 참). 맞은 사람이 lf 이고 G 이면 S12 를 보낸 뒤 속도를 맞기 전으로 되돌린다 (wn.java:886-892).
    // G 가 아니면(무적 틱 안 더 센 타격) S12 도 되돌림도 없다 — 서버 속도에 ☃x 덤만 남는다
    let (ax, az, yaw) = (srv.players[i].x, srv.players[i].z, srv.players[i].yaw);
    let prev = srv.players[t].vel;
    let mut v = prev;
    if flag {
        let mut r = crate::jrand::JRandom::new(srv.tick as i64 ^ srv.players[t].eid as i64);
        let kb = crate::player_phys::knockback(prev, ax - srv.players[t].x, az - srv.players[t].z, &mut || r.next_double());
        v = kb;
    }
    if k > 0 {
        // ☃.g(-sin(yaw)·k·0.5, 0.1, cos(yaw)·k·0.5); 공격자 v·x ×0.6, d(false) 달리기 끔
        let rad = yaw * std::f32::consts::PI / 180.0;
        v.x += (-crate::mob::phys::mc_sin(rad) * k as f32 * 0.5) as f64;
        v.y += 0.1;
        v.z += (crate::mob::phys::mc_cos(rad) * k as f32 * 0.5) as f64;
        srv.players[i].vel.x *= 0.6;
        srv.players[i].vel.z *= 0.6;
        crate::attr_sync::set_sprinting(srv, i, false);
    }
    // 1.7.10 yz.r(sa) 에는 wn.java:887 의 `lf && G` 블록이 없다: 속도는 되돌리지 않고 H(velocityChanged)가
    // 남아 트래커 my.a(List) 끝 `if (a.H) { b(new hy(a)); a.H = false; }` 가 주변 + 자기에게 S12 를 보낸다 (아래 끝에서)
    let v17 = crate::ver::current() == crate::ver::SrvVer::V1_7_10;
    if v17 {
        srv.players[t].vel = v;
    } else if flag {
        // lf && G: 맞은 사람에게만 S12 (hm), G = false, 속도는 되돌림
        let c = |x: f64| (x.clamp(-3.9, 3.9) * 8000.0) as i16;
        let mut o = Out::id(0x12);
        o.varint(srv.players[t].eid).i16(c(v.x)).i16(c(v.y)).i16(c(v.z));
        srv.players[t].conn.send(o);
        srv.players[t].vel = prev;
    } else {
        srv.players[t].vel = v;
    }
    let teid = srv.players[t].eid;
    // b(☃) 치명 입자 S0B 4, c(☃) 마법 치명 S0B 5 — 주변(공격자 포함)
    if crit {
        let mut o = Out::id(0x0B);
        o.varint(teid).u8(4);
        srv.broadcast(o);
    }
    if ench > 0.0 {
        let mut o = Out::id(0x0B);
        o.varint(teid).u8(5);
        srv.broadcast(o);
    }
    if fire > 0 {
        srv.players[t].fire = srv.players[t].fire.max(fire * 4 * 20);
    }
    // ---- mods v5 4단계 ---- v5 아이템 hit_entity 훅 (hitEntity 자리, 정품 도구 닳기 앞)
    #[cfg(feature = "mods")]
    crate::v5::srvitem::on_hit_entity(srv, i, teid);
    crate::mob::living::damage_held_pub(srv, i);
    // this.a(0.3F) 허기
    srv.players[i].exhaustion += 0.3;
    if v17 && flag {
        // 1.7.10 트래커 my.b(ft): 추적하는 플레이어들 + 자기(mw) — isrv 는 같은 srv 전체 (치명 입자 S0B 와 같은 근사).
        // 트래커는 다음 월드 틱에 돌므로 이 공격의 다른 패킷 뒤
        let c = |x: f64| (x.clamp(-3.9, 3.9) * 8000.0) as i16;
        let mut o = Out::id(0x12);
        o.varint(teid).i16(c(v.x)).i16(c(v.y)).i16(c(v.z));
        srv.broadcast(o);
    }
}

/// 피해 (pr.a(ow, float) attackEntityFrom 의 간단판: 무적 틱, 갑옷, 죽음)
pub fn hurt(srv: &mut Server, i: usize, amount: f32, death_json: &str, armor: bool) {
    hurt_ex(srv, i, amount, death_json, armor);
}

/// hurt 와 같고, 결과를 돌려준다: None = 피해 없음(pr.a 가 false), Some(flag) = 들어감.
/// flag 는 pr.a(ow, float) 의 ☃ — 무적 틱 안 「더 센 타격」 차이만 들어간 경우 false (넉백·맞음 상태 없음)
pub fn hurt_ex(srv: &mut Server, i: usize, amount: f32, death_json: &str, armor: bool) -> Option<bool> {
    // ---- mods v6 서버 ---- ENTITY_DAMAGE PRE: 막으면 정품 attackEntityFrom 이 false 인 것과 같음 (None), 피해 고치기
    let attacker = crate::v5::event::take_attacker();
    // ---- s1122 ---- 방패 막기 출처 (1.8.9 서버에서는 아무도 set 하지 않아 늘 None) — 남은 값이 새지 않게 먼저 꺼낸다
    let shield_src = crate::v1122::shield::take();
    let amount = crate::v5::event::player_damage_pre(srv, i, amount, death_json, attacker)?;
    TRACK_ATTACKER.with(|a| a.set(attacker)); // ---- fix12s-core ---- 전투 추적기에 넘김
    let r = hurt_ex_inner(srv, i, amount, death_json, armor, shield_src);
    TRACK_ATTACKER.with(|a| a.set(-1));
    if r == Some(true) && attacker >= 0 && !death_json.contains("death.attack.thorns") {
        apply_thorns(srv, i, attacker);
    }
    if r.is_some() {
        crate::v5::event::player_damage_post(srv, i, amount, death_json, attacker);
    }
    r
}

/// acv.b(pr, pk, int) EnchantmentThorns.onUserHurt: 갑옷에 가시(7) I~III 가 있으면 level×0.15 확률로
/// 공격자(플레이어·몹)에게 1..=4 마법 피해를 되돌리고, 발동 시 내구도 3·실패 시 1 소모
fn apply_thorns(srv: &mut Server, i: usize, attacker: i32) {
    if i >= srv.players.len() {
        return;
    }
    let victim_eid = srv.players[i].eid;
    if attacker == victim_eid {
        return;
    }
    let (level, slot) = {
        let p = &srv.players[i];
        let mut max_lvl = 0;
        let mut slots = Vec::new();
        for (idx, piece) in p.inv.armor.iter().enumerate() {
            let l = crate::enchant::level(piece.as_ref(), crate::enchant::THORNS);
            if l > 0 {
                if l > max_lvl {
                    max_lvl = l;
                }
                slots.push(idx);
            }
        }
        if max_lvl <= 0 || slots.is_empty() {
            return;
        }
        let chosen = crate::enchant::with_rng(|r| slots[r.next_int_n(slots.len() as i32) as usize]);
        (max_lvl, chosen)
    };
    let (hit, dmg) = crate::enchant::with_rng(|r| {
        if r.next_float() < 0.15 * level as f32 {
            let d = if level > 10 { (level - 10) as f32 } else { (1 + r.next_int_n(4)) as f32 };
            (true, d)
        } else {
            (false, 0.0)
        }
    });
    let wear = if hit { 3 } else { 1 };
    if !srv.players[i].creative() {
        if let Some(piece) = srv.players[i].inv.armor[slot].as_mut() {
            if crate::enchant::with_rng(|r| crate::enchant::damage_item(piece, wear, true, r)) {
                srv.players[i].inv.armor[slot] = None;
            }
        }
    }
    if !hit {
        return;
    }
    if let Some(att_i) = srv.players.iter().position(|p| p.eid == attacker) {
        let vname = srv.players[i].name.clone();
        let aname = srv.players[att_i].name.clone();
        let json = format!("{{\"translate\":\"death.attack.thorns\",\"with\":[\"{aname}\",\"{vname}\"]}}");
        hurt(srv, att_i, dmg, &json, true);
    } else if srv.mobs.list.iter().any(|m| m.eid == attacker) {
        crate::mob::living::hurt_mob(srv, attacker, dmg, crate::mob::living::Source::Magic { by: victim_eid }, None, None);
    }
}

thread_local! {
    /// ---- fix12s-core ---- 이번 피해의 때린 쪽 eid (hurt_ex 가 v5 이벤트에서 꺼낸 값, 없으면 -1) → combat_track::track
    static TRACK_ATTACKER: std::cell::Cell<i32> = const { std::cell::Cell::new(-1) };
}

pub(super) fn hurt_ex_inner(srv: &mut Server, i: usize, amount: f32, death_json: &str, armor: bool, shield_src: Option<crate::v1122::shield::Src>) -> Option<bool> {
    let difficulty = srv.level.difficulty();
    // pr.a(ow, float): 불 피해(ow.o isFireDamage: inFire·onFire·lava) 는 화염 저항(pe.n, 12) 이면 없음
    if crate::enchant::Hurt::from_death(death_json) == crate::enchant::Hurt::Fire && crate::potion::has(srv, i, 12) {
        return None;
    }
    {
        let p = &srv.players[i];
        // wn.a(ow, float) 676-677: bA.a(disableDamage — 창작·관전) && !ow.g() 이면 없음. ow.g() canHarmInCreative 는 outOfWorld(ow.j) 만
        let void = death_json.contains("death.attack.outOfWorld");
        if p.dead || ((p.mode == 1 || p.mode == 3) && !void) || amount <= 0.0 {
            return None;
        }
        // lf.a(ow, float): 전용 서버 + pvp 이면 낙하는 무적을 뚫는다. 아니면 bQ > 0 동안 outOfWorld 말고는 안 받음
        let fall = srv.props.dedicated && srv.props.pvp && (death_json.contains("death.attack.fall") || death_json.contains("death.fell"));
        if !fall && p.spawn_invuln > 0 && !death_json.contains("death.attack.outOfWorld") {
            return None;
        }
    }
    // wn.a(ow, float): 자고 있으면 깨운다 (a(true, true, false))
    if srv.players[i].sleeping {
        crate::sleep::wake(srv, i, true, true, false);
    }
    let v12 = crate::v1122::combat::on(srv); // ---- s1122 ----
    let mut amount = amount;
    // ---- s1122 ---- vp.a(ur, float) 무적 검사 앞: 피해 > 0 && f(ur) 막을 수 있으면 j(피해) 방패 닳기 → 피해 0 →
    // 발사체 아니면 c(때린 쪽) → ☃ blocked. 그 뒤 무적 틱·d(ur, 0) (갑옷은 aec.a 가 최소 1 닳는다) 은 그대로 간다
    let mut blocked = false;
    if v12 && amount > 0.0 {
        if let Some(s) = shield_src.filter(|s| crate::v1122::shield::can_block(srv, i, armor, s)) {
            crate::v1122::shield::on_block(srv, i, amount, &s);
            amount = 0.0;
            blocked = true;
        }
    }
    let p = &mut srv.players[i];
    let flag;
    if p.hurt_time > 10 {
        if amount <= p.last_damage {
            return None;
        }
        let extra = amount - p.last_damage;
        p.last_damage = amount;
        amount = extra;
        flag = false;
    } else {
        p.last_damage = amount;
        p.hurt_time = 20;
        flag = true;
    }
    // wn.d(ow, float) 748-753: !ow.e() (막을 수 있는 피해) && bW() 칼 막기 && 피해 > 0 이면 (1 + 피해) × 0.5 — 갑옷 계산 앞
    // ---- s1122 ---- 1.12.2: 칼 막기 없음 · vp.b up.a(피해, 방어, 강도) · vp.c 보호 인챈트 up.a(피해, epf) · 허기 0.1 (ur.y)
    if v12 {
        if armor {
            crate::combat::damage_armor(p, amount);
            let def: i32 = p.inv.armor.iter().flatten().map(|a| crate::items::armor_points(a.id)).sum();
            amount = crate::v1122::combat::after_armor(amount, def as f32, crate::v1122::combat::toughness(&p.inv.armor));
        }
        let h = crate::enchant::Hurt::from_death(death_json);
        if h != crate::enchant::Hurt::Starve {
            if h != crate::enchant::Hurt::Void {
                if let Some(amp) = crate::potion::amplifier(p.eid, 11) {
                    amount = amount * (25 - (amp + 1) * 5) as f32 / 25.0;
                }
            }
            if amount <= 0.0 {
                amount = 0.0;
            } else {
                let epf = crate::v1122::combat::protection_epf(&p.inv.armor, h);
                if epf > 0 {
                    amount = crate::v1122::combat::after_magic(amount, epf as f32);
                }
            }
        }
    } else {
    if armor && crate::items::is_blocking(p) && amount > 0.0 {
        amount = (1.0 + amount) * 0.5;
    }
    if armor {
        // pr.b(ow, float) applyArmorCalculations: 갑옷 닳기 (wn.j → wm.a(float)) 다음 (25 - 방어) / 25
        crate::combat::damage_armor(p, amount);
        let def: i32 = p.inv.armor.iter().flatten().map(|a| crate::items::armor_points(a.id)).sum();
        amount = amount * (25 - def.min(24)) as f32 / 25.0;
    }
    // pr.c(ow, float) applyPotionDamageCalculations: 저항 물약·보호 인챈트 (combat.rs)
    amount = crate::combat::after_armor(p, amount, death_json);
    }
    let _ = difficulty;
    // wn.d 754-755: var7 = max(피해 − 흡수, 0); m(흡수 − (피해 − var7)) — 흡수부터 깎고 남은 것만 체력
    let left = (amount - p.absorption).max(0.0);
    p.absorption = (p.absorption - (amount - left)).max(0.0);
    let amount = left;
    let mut taken = None;
    let mut track_before = None;
    if amount != 0.0 {
        // wn.d 757: a(ow.f()) — 허기 피해 0.3 (막을 수 없는 ow.k()/m() 은 0)
        if armor {
            p.exhaustion += if v12 { 0.1 } else { 0.3 };
        }
        // i(bn() − var7): ns.a(값, 0, 최대 체력)
        track_before = Some(p.health);
        p.health = (p.health - amount).clamp(0.0, p.max_health());
        // wn.d 761: var7 < 3.4028235E37 이면 a(na.x, round(var7 × 10))
        if amount < 3.4028235e37 {
            taken = Some((amount * 10.0).round() as i32);
        }
    }
    let eid = p.eid;
    if let Some(t) = taken {
        srv.add_stat(i, "stat.damageTaken", t);
    }
    // ---- fix12s-core ---- wn.d(ow, float) 762줄 / vp.d: 체력을 깎은 바로 뒤 bs().a(ow, 체력, 피해) trackDamage
    if let Some(h) = track_before {
        let a = TRACK_ATTACKER.with(|a| a.get());
        crate::combat_track::track(srv, i, a, h);
    }
    // pr.a(ow, float): ☃(flag) 일 때만 S19 상태 2 = 맞음 (빨개짐·자기 소리) — 무적 틱 안 「더 센 타격」 차이는 상태 없음
    if flag {
        // ---- s1122 ---- vp.a: 막았으면 상태 29 (방패 소리), 아니면 2
        let mut st = Out::id(0x1A);
        st.i32(eid).i8(if blocked { 29 } else { 2 });
        srv.broadcast(st);
    }
    // S06 은 여기서 안 보낸다: 정품은 lf.l() (lm.a(ip) 이동 패킷 처리) 이 bn() != bL 을 보고 보낸다 (lf.java:208-213) —
    // 순서 S19 2 → S29 → S12 → (다음 이동 패킷) S06. isrv 는 이동 패킷(server.rs on_move) 또는 그 틱 player_tick 끝에서 보낸다
    // pr.a(ow, float) 끝: 죽으면 bp() 죽음 소리 뒤 a(ow) onDeath, 아니면 bo() 피격 소리 — 둘 다 flag 일 때만.
    // wn.a(String, float, float) → lb.a(wn, …) sendToAllNearExcept: 맞은 사람 자신은 뺀다. 음량 bB() = 1, 피치 bC() (어른)
    let mut dead = srv.players[i].health <= 0.0;
    // ---- s1122 ---- vp.a: 체력 ≤ 0 이면 먼저 e(ur) 토템 — 쓰면 죽음 소리·onDeath 둘 다 없고 피격 소리도 없다
    let mut saved = false;
    if dead && v12 && crate::v1122::shield::totem(srv, i, death_json.contains("death.attack.outOfWorld")) {
        dead = false;
        saved = true;
    }
    if flag && !saved {
        let name = if dead { "game.player.die" } else { "game.player.hurt" };
        let pitch = (rand_f32(srv) - rand_f32(srv)) * 0.2 + 1.0;
        let (x, y, z) = (srv.players[i].x, srv.players[i].y, srv.players[i].z);
        crate::mob::sound_except(srv, Some(eid), name, x, y, z, 1.0, pitch);
    }
    // ---- isrv12b ---- vp.a 끝: m.A entity_hurt_player · 죽으면 oq.a(ur) 의 m.c entity_killed_player
    crate::v1122::advance::player_hurt(srv, i, shield_src, death_json, amount, blocked, dead);
    if dead {
        die(srv, i, death_json);
        // 죽으면 player_tick·on_move 가 dead 라 건너뛰므로 여기서 (정품도 죽은 클라의 C03 → lf.l 이 S06 0 을 onDeath 뒤에 보냄)
        srv.send_health(i);
    }
    if blocked {
        // vp.a 는 !blocked || 피해 > 0 을 돌려준다 — 막으면 피해 0 이므로 false (때린 쪽은 nodamage 소리)
        return None;
    }
    Some(flag)
}

/// 피치용 [0,1) 실수. 미확인: 정품은 엔티티마다 Random(V) — 여기는 서버 xorshift (값 순서는 정품과 비트 일치 아님)
pub(crate) fn rand_f32(srv: &mut Server) -> f32 {
    (srv.rand() >> 40) as f32 / (1u64 << 24) as f32
}

/// lf.a(ow) onDeath: 죽음 알림, 소지품 떨어뜨림 (keepInventory 아니면)
pub(super) fn die(srv: &mut Server, i: usize, death_json: &str) {
    srv.players[i].dead = true;
    // wn.onDeath 452-453: this.b(na.y) = deaths +1, this.a(na.h) = timeSinceDeath 0
    srv.add_stat(i, "stat.deaths", 1);
    srv.set_stat(i, "stat.timeSinceDeath", 0);
    // ---- mob1165 ---- 1.16 bfw/aah 죽음: time_since_rest 도 0
    if crate::flat::on() {
        srv.set_stat(i, "stat.timeSinceRest", 0);
    }
    let pname = srv.players[i].name.clone();
    crate::scoreboard::on_death(srv, &pname);
    crate::potion::clear(srv, i);
    let eid = srv.players[i].eid;
    let mut st = Out::id(0x1A);
    st.i32(eid).i8(3);
    srv.broadcast(st);
    // ---- fix12s-core ---- 1.12 oq.a(ur) 첫 줄: jo ENTITY_DIED (사망 화면 원인 글) — 1.8.9 lf.a(ow) 엔 없다
    if crate::ver::current().v19() {
        let show = srv.level.rule_bool("showDeathMessages");
        crate::combat_track::on_death_v19(srv, i, death_json, show);
    }
    if srv.level.rule_bool("showDeathMessages") {
        srv.chat_all_json(death_json);
    }
    if !srv.level.rule_bool("keepInventory") {
        // ---- fix12s-core ---- 1.12 oq.a(ur): keepInventory 아니고 관전 아니면 aed.cV() destroyVanishingCursedItems 먼저 —
        // 가방(주·갑옷·보조손)에서 소실 저주(71) 붙은 것은 떨구지 않고 없앤다
        if crate::ver::current().v19() && srv.players[i].mode != 3 {
            let p = &mut srv.players[i];
            for s in p.inv.main.iter_mut().chain(p.inv.armor.iter_mut()).chain(std::iter::once(&mut p.inv.offhand)) {
                if s.as_ref().is_some_and(|it| crate::enchant::level(Some(it), crate::enchant::VANISHING_CURSE) > 0) {
                    *s = None;
                }
            }
        }
        let p = &mut srv.players[i];
        let mut all: Vec<Item> = Vec::new();
        // aec.n() dropAllItems: 주 → 갑옷 → 보조손(1.12 만, 1.8.9 는 늘 비어 있음)
        for s in p.inv.main.iter_mut().chain(p.inv.armor.iter_mut()).chain(std::iter::once(&mut p.inv.offhand)).chain(p.inv.craft.iter_mut()) {
            if let Some(it) = s.take() {
                all.push(it);
            }
        }
        if let Some(c) = p.inv.cursor.take() {
            all.push(c);
        }
        for it in all {
            entity::drop_from_player(srv, i, it, false);
        }
        // 경험치는 레벨×7 (최대 100) 만큼 구슬로 (xp.rs)
        crate::xp::on_death(srv, i);
        let p = &mut srv.players[i];
        p.xp_level = 0;
        p.xp_bar = 0.0;
        p.xp_total = 0;
        srv.send_inventory(i);
        srv.send_xp(i);
    }
    // ---- fix12s-core ---- lf.a(ow) 끝 / oq.a(ur) 끝: bs().g() — 죽었으니 기록을 비우고 전투 중이었으면 S42 END_COMBAT
    crate::combat_track::reset_check(srv, i);
}

/// C16 리스폰 (ServerConfigurationManager.recreatePlayerEntity): 침대 스폰 또는 세계 스폰, 체력·허기 처음으로, S07
pub fn respawn(srv: &mut Server, i: usize) {
    // 새 lf: W = 0, e = null, bQ = 60
    srv.players[i].ticks_existed = 0;
    // ---- fix12s-core ---- 새 lf 는 새 CombatTracker
    srv.players[i].combat = Default::default();
    // 새 lf: wn.aX movementSpeed 기본값 0.1 → dirty (트래커 첫 b() 에 S20)
    srv.players[i].attr_dirty |= crate::attr_sync::MOVE_SPEED;
    srv.players[i].spawn_invuln = 60;
    srv.players[i].rail_start = None;
    // lx.a(lf, int, boolean): 옛 플레이어 엔티티는 없어진다(I) → 거기 묶인 끈은 ps.ca 에서 풀림(떨굼)
    let peid = srv.players[i].eid;
    let held: Vec<i32> = srv.mobs.list.iter().filter(|m| m.leashed && m.leash == Some(peid)).map(|m| m.eid).collect();
    for e in held {
        crate::lead::clear(srv, e, true, true);
    }
    // 네더·엔드에서 죽으면 겉세계로 옮겨 거기서 리스폰 (rs-dim)
    if crate::dim::respawn_elsewhere(srv, i) {
        return;
    }
    // lx.a(lf, int, boolean): 침대·네더 정박기(또는 강제 스폰) 자리 — 없으면 S2B 0 을 보내고 세계 스폰
    let bed = crate::sleep::respawn_spot(srv, i);
    if bed.is_none() && crate::dim::respawn_fallback_overworld(srv, i) {
        return;
    }
    // ---- fix12s-core ---- 새 oq 생성자의 spawnRadius 흩뿌리기 (1.9 이후 서버만 — v1122::spawn12)
    let (wx, wy, wz) = crate::v1122::spawn12::spawn_pos(srv);
    {
        let p = &mut srv.players[i];
        p.dead = false;
        p.sleeping = false;
        p.health = 20.0;
        p.food = 20;
        p.saturation = 5.0;
        p.exhaustion = 0.0;
        p.fall = 0.0;
        p.fire = -20;
        p.fire_flag = false;
        p.air = 300;
        // 새 lf: DataWatcher 17 흡수 0 (클라도 새 엔티티라 0 으로 안다)
        p.absorption = 0.0;
        p.sent_absorption = Some(0.0);
        p.sent_health = None;
        p.vehicle = None;
        p.steer = (0.0, 0.0, false);
        // 새 lf 는 달리지 않음 (pk 플래그 0 — 달리기 수정자 없음)
        p.sprinting = false;
        // ---- bug19 ---- 새 몸은 깃발 7 꺼짐·bq(활공 틱) 0 (1.16 aah 생성자 · 1.12 oq — restoreFrom/copyFrom 은 깃발을 안 옮김).
        // 새 몸의 DataItem 은 만들 때 모두 「더러움」(1.16 uv$a · 1.12 nb$a 생성자의 dirty = true) → 첫 트래커 전송(1.16 aaf.b 241줄 packDirty → ra)이
        // 새 몸 값 전부를 자기에게도 보낸다 (정품 1.16.5 중계 기록: 리스폰 40ms 뒤 META 4 0번=00 …0b 까지). 보낸 값 기록을 비워 다음 틱에 전부
        p.v12.fall_flying = false;
        p.v12.fly_ticks = 0;
        p.sent_meta = None;
    }
    let mut o = Out::id(0x07);
    o.i32(srv.world.dim).u8(srv.level.difficulty()).u8(srv.players[i].mode as u8).string(&crate::server::level_type(&srv.level.generator()));
    srv.players[i].conn.send(o);
    let eid = srv.players[i].eid;
    crate::mob::forget_player(srv, eid);
    srv.teleport(i, Some(bed.map(|(x, y, z)| (x, y, z, 0.0, 0.0)).unwrap_or((wx, wy, wz, 0.0, 0.0))));
    let a = crate::server::abilities_packet(&srv.players[i]);
    srv.players[i].conn.send(a);
    srv.send_inventory(i);
    srv.send_health(i);
    srv.send_xp(i);
    let tp = srv.time_packet();
    srv.players[i].conn.send(tp);
    // ServerConfigurationManager.a(lf, int, boolean) recreatePlayerEntity: 옛 엔티티를 트래커에서 빼고(S13)
    // 같은 eid 로 새로 넣는다(S0C + 장비). 정품 클라는 죽은 엔티티를 deathTime 20 에 스스로 지우므로 이게 없으면 안 보인다
    // ---- isrvscale ---- la.b(옛 lf) → la.a(새 lf) (ptrack.rs): 보던 사람에게 S13, 범위·청크 규칙으로 다시 보이기
    let _ = eid;
    srv.players[i].sent_equip = crate::server::equipment(&srv.players[i]);
    crate::ptrack::remove(srv, i);
    crate::ptrack::add(srv, i);
}

#[cfg(test)]
mod pvp_tests {
    use crate::server::test_server;

    fn add(srv: &mut crate::server::Server, x: f64) -> (usize, std::sync::mpsc::Receiver<crate::conn::Msg>) {
        let (conn, rx) = crate::conn::Conn::test();
        let eid = 1 + srv.players.len() as i32;
        let mut p = crate::player::Player::new(eid, format!("p{eid}"), eid as u128, conn);
        p.joined = true;
        p.x = x;
        p.y = 4.0;
        p.z = 0.5;
        p.on_ground = true;
        srv.players.push(p);
        (srv.players.len() - 1, rx)
    }

    /// 받은 S12 (eid, vx, vy, vz)
    fn s12(rx: &std::sync::mpsc::Receiver<crate::conn::Msg>) -> Vec<(i16, i16, i16)> {
        let mut out = Vec::new();
        while let Ok(m) = rx.try_recv() {
            if let crate::conn::Msg::Packet(b) = m {
                if b[0] == 0x12 {
                    let mut i = 1;
                    while b[i] & 0x80 != 0 {
                        i += 1;
                    }
                    i += 1;
                    let r = |j: usize| i16::from_be_bytes([b[j], b[j + 1]]);
                    out.push((r(i), r(i + 2), r(i + 4)));
                }
            }
        }
        out
    }

    /// wn.f → pr.a(ow,f) → pr.a(pk,f,dx,dz): 맨손, 안 달림 → 맞은 쪽으로 (0.4, 0.4, 0) 밀림.
    /// 달리면 ☃x=1 → yaw -90(+x 바라봄) 에서 x +0.5, y +0.1. 무적 틱 안 같은 세기는 아무것도 없음.
    #[test]
    fn pvp_hit_sends_vanilla_knockback() {
        let mut srv = test_server("pvp-kb", 2);
        let (a, _ra) = add(&mut srv, 0.5);
        let (v, rv) = add(&mut srv, 1.5);
        srv.players[a].yaw = -90.0;
        let veid = srv.players[v].eid;
        super::use_entity(&mut srv, a, veid, 1);
        assert_eq!(s12(&rv), vec![(3200, 3200, 0)]);
        // 무적 틱 안 같은 세기: 피해·넉백 없음
        super::use_entity(&mut srv, a, veid, 1);
        assert!(s12(&rv).is_empty());
        // 무적이 풀린 뒤 달리며 때리기
        srv.players[v].hurt_time = 0;
        srv.players[a].sprinting = true;
        super::use_entity(&mut srv, a, veid, 1);
        let got = s12(&rv);
        assert_eq!(got.len(), 1);
        let (x, y, z) = got[0];
        assert_eq!((x, y), (7200, 4000));
        assert!(z.abs() <= 1, "z {z}");
        assert!(!srv.players[a].sprinting, "때리면 달리기가 꺼진다 (d(false))");
    }

    /// 1.7.10 yz.r(sa): wn.java:887 의 `lf && G` 블록이 없다 — 서버 속도가 그대로 남고, 트래커(my.a 끝 hy)가
    /// 맞은 사람 + 주변(때린 사람 포함)에게 S12. 다음 타격은 남은 속도의 절반에 더한다 (sv.a(sa,f,d,d) 의 v /= 2).
    #[test]
    fn pvp_hit_knockback_1710_tracker() {
        struct V17;
        impl Drop for V17 {
            fn drop(&mut self) {
                crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
            }
        }
        let mut srv = test_server("pvp-kb17", 2);
        let (a, ra) = add(&mut srv, 0.5);
        let (v, rv) = add(&mut srv, 1.5);
        srv.players[a].yaw = -90.0;
        let veid = srv.players[v].eid;
        let _g = V17;
        crate::ver::set_current(crate::ver::SrvVer::V1_7_10);
        super::use_entity(&mut srv, a, veid, 1);
        assert_eq!(s12(&rv), vec![(3200, 3200, 0)]);
        assert_eq!(s12(&ra), vec![(3200, 3200, 0)], "때린 쪽도 트래커로 받는다");
        let vel = srv.players[v].vel;
        assert!((vel.x - 0.4).abs() < 1e-6 && (vel.y - 0.4).abs() < 1e-6 && vel.z.abs() < 1e-6, "속도를 되돌리지 않는다: {vel:?}");
        // 무적 틱 안 같은 세기: 아무것도 없음
        super::use_entity(&mut srv, a, veid, 1);
        assert!(s12(&rv).is_empty());
        // 무적이 풀린 뒤: 남은 (0.4,0.4,0) 의 절반 + (0.4, 0.4) → x 0.6, y 0.6 → 0.4 로 자름
        srv.players[v].hurt_time = 0;
        super::use_entity(&mut srv, a, veid, 1);
        assert_eq!(s12(&rv), vec![(4800, 3200, 0)]);
    }

    fn ids(rx: &std::sync::mpsc::Receiver<crate::conn::Msg>) -> Vec<u8> {
        let mut v = Vec::new();
        while let Ok(m) = rx.try_recv() {
            if let crate::conn::Msg::Packet(b) = m {
                v.push(b[0]);
            }
        }
        v
    }

    /// 정품 클라는 죽은 플레이어를 스스로 지운다 → 리스폰하면 남들에게 S13 뒤 S0C(+장비 S04) 가 가야 다시 보인다.
    /// 장비가 바뀌면 틱마다 남들에게 S04.
    #[test]
    fn respawn_recreates_player_and_equipment_syncs() {
        let mut srv = test_server("respawn-vis", 2);
        let (a, _ra) = add(&mut srv, 0.5);
        let (b, rb) = add(&mut srv, 3.5);
        // ---- isrvscale ---- 정품 트래커(ptrack): 서로의 청크를 받았고 트래커에 들어가 있어야 보인다 (lh.e)
        for k in [a, b] {
            srv.players[k].sent.insert((0, 0));
        }
        crate::ptrack::add(&mut srv, a);
        crate::ptrack::add(&mut srv, b);
        srv.players[a].inv.armor[0] = Some(crate::proto::Item::new(310, 1, 0));
        srv.players[a].dead = true;
        let _ = ids(&rb);
        srv.world.dim = 0; // test_server 는 평지 세계를 dim 1 로 연다 — 겉세계 리스폰 경로를 보려고
        super::respawn(&mut srv, a);
        let got = ids(&rb);
        let p13 = got.iter().position(|&x| x == 0x13).unwrap_or_else(|| panic!("S13 없음: {got:x?}"));
        let p0c = got.iter().position(|&x| x == 0x0C).expect("S0C");
        assert!(p13 < p0c, "S13 다음 S0C: {got:x?}");
        assert!(got[p0c..].contains(&0x04), "다이아 투구 S04: {got:x?}");
        // 손에 칼을 들면 다음 틱에 S04
        let h = srv.players[a].inv.held;
        srv.players[a].inv.main[h] = Some(crate::proto::Item::new(276, 1, 0));
        super::player_tick(&mut srv, a);
        assert!(ids(&rb).contains(&0x04), "든 것 S04");
        super::player_tick(&mut srv, a);
        assert!(!ids(&rb).contains(&0x04), "안 바뀌면 안 보냄");
        let _ = b;
    }

    /// ---- bug19 ---- #19: 겉날개로 날다 땅에 박혀 죽은 몸 — 정품은 죽은 플레이어도 aiStep 끝 updateFallFlying(1.16 aqm.r · 1.12 vp.r)이 돌아
    /// 땅 위면 깃발 7 을 끄고 자기에게 S1C 를 보낸다 (클라가 리스폰 때 옛 깃발을 복사하므로 이게 없으면 활공 자세가 남음).
    /// 리스폰한 새 몸은 깃발 7 꺼짐 + 값 전부를 다시 보냄 (보낸 값 기록 비움).
    #[test]
    fn dead_body_on_ground_clears_fall_flying_and_tells_self() {
        let mut srv = test_server("bug19-dead-ely", 2);
        srv.props.ver = crate::ver::SrvVer::V1_12_2;
        crate::ver::set_current(crate::ver::SrvVer::V1_12_2);
        let (a, ra) = add(&mut srv, 0.5);
        srv.players[a].inv.armor[2] = Some(crate::proto::Item::new(crate::v1122::elytra::ELYTRA, 1, 0));
        srv.players[a].v12.fall_flying = true;
        crate::player_env::sync_meta(&mut srv, a);
        assert_eq!(srv.players[a].sent_meta.unwrap().0 as u8 & 0x80, 0x80);
        let _ = ids(&ra);
        // 땅에 닿는 틱에 낙댐으로 죽음 → 다음 틱 (죽은 채)
        srv.players[a].on_ground = true;
        srv.players[a].dead = true;
        super::player_tick(&mut srv, a);
        assert!(!srv.players[a].v12.fall_flying, "죽은 몸도 땅 위면 깃발 7 꺼짐");
        let mut flags = None;
        while let Ok(m) = ra.try_recv() {
            if let crate::conn::Msg::Packet(b) = m {
                // S1C eid(1바이트) · 0번 바이트
                if b[0] == 0x1C && b[1] as i32 == srv.players[a].eid && b[2] == 0 {
                    flags = Some(b[3]);
                }
            }
        }
        assert_eq!(flags.map(|f| f & 0x80), Some(0), "자기에게 깃발 0x80 꺼진 S1C");
        // 공중에서 죽어 아직 켜진 채 리스폰: 새 몸은 꺼짐 + 새 몸 값 전부를 다시 보냄 (정품 첫 packDirty)
        srv.players[a].v12.fall_flying = true;
        srv.players[a].v12.fly_ticks = 7;
        crate::player_env::sync_meta(&mut srv, a);
        srv.world.dim = 0;
        super::respawn(&mut srv, a);
        assert!(!srv.players[a].v12.fall_flying);
        assert_eq!(srv.players[a].v12.fly_ticks, 0);
        assert_eq!(srv.players[a].sent_meta, None);
        crate::player_env::sync_meta(&mut srv, a);
        assert_eq!(srv.players[a].sent_meta.unwrap().0 as u8 & 0x80, 0);
    }

    /// ---- postfx ---- lf.f(pk)/e(pk)/t_(): 관전자가 몹을 왼쪽 클릭하면 S43 Camera(몹 eid) 를 보내고,
    /// 웅크리기(Shift)하면 S43 Camera(자기 eid) 로 풀린다.
    #[test]
    fn spectator_click_mob_sends_s43_camera_and_sneak_clears() {
        let mut srv = test_server("spectate-cam", 1);
        let (p, rp) = add(&mut srv, 0.5);
        srv.players[p].mode = 3;
        let (px, py, pz) = (srv.players[p].x, srv.players[p].y, srv.players[p].z);
        let eid = crate::mob::summon(&mut srv, crate::mob::Kind::Creeper, px + 2.0, py, pz);
        let _ = ids(&rp);
        super::use_entity(&mut srv, p, eid, 1);
        assert_eq!(srv.players[p].spectating, Some(eid));
        assert!(ids(&rp).contains(&0x43), "관전 클릭 시 S43 Camera 전송");
        // 웅크리면 다음 틱에 자기 시점으로 복귀
        srv.players[p].sneaking = true;
        super::player_tick(&mut srv, p);
        assert_eq!(srv.players[p].spectating, None);
        assert!(ids(&rp).contains(&0x43), "웅크리면 S43 Camera 복귀 전송");
    }
}
