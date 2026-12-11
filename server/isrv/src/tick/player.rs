//! 플레이어 틱·이동 (lf.t_ onUpdate · wn.m · 통계 걸음)

use super::*;

/// lm 이 위치를 받아들인 뒤: 낙하 거리(pk.a(double, boolean, afh, cj) updateFallState), 이동 허기(wn.k addMovementStat), 점프 허기
pub fn moved(srv: &mut Server, i: usize, dx: f64, dy: f64, dz: f64, was_ground: bool, on_ground: bool) {
    let (fx, fy, fz) = {
        let p = &srv.players[i];
        (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32)
    };
    let feet = srv.world.get(fx, fy, fz) >> 4;
    let below = srv.world.get(fx, (srv.players[i].y - 0.2).floor() as i32, fz) >> 4;
    let on_slime = below == 165 || feet == 165;
    let in_water = is_water(feet) || is_water(srv.world.get(fx, (srv.players[i].y + 0.4).floor() as i32, fz) >> 4);
    let climbing = matches!(feet, 65 | 106);
    let v12 = crate::v1122::combat::on(srv); // ---- s1122 ----
    let p = &mut srv.players[i];
    // 낙하 거리(O)는 모드와 상관없이 쌓인다 — pk.a(double, boolean, afh, cj) updateFallState 에 모드 검사가 없고,
    // 크리에이티브는 wn.e(float, float) fall 의 `!bA.c`(비행 허용) 에서 피해만 빠진다. O 를 지우면 wn.f 치명(O > 0) 이 안 난다
    if p.mode == 1 || p.mode == 3 || p.flying {
        // 땅에 닿으면 O = 0 (피해 없음: may_fly). 허기: wn.a(float) addExhaustion 은 bA.a(무적) 이면 안 쌓고, 비행 중 이동은 wn.k 에서 허기 없음
        if in_water || climbing {
            p.fall = 0.0;
        } else if on_ground {
            p.fall = 0.0;
        } else if dy < 0.0 {
            p.fall -= dy as f32;
        }
        return;
    }
    // 점프 (lm: onGround 였다가 떨어지며 dy>0 → jump(): 0.2, 달리면 0.8)
    // ---- s1122 ---- 1.12.2: aed.cu() 점프 0.05 (달리며 0.2), aed.k() 물 0.01·달리기 0.1·걷기 0 /cm
    if v12 {
        if was_ground && !on_ground && dy > 0.0 {
            p.exhaustion += if p.sprinting { 0.2 } else { 0.05 };
        }
        let cm = ((if in_water { dx * dx + dy * dy + dz * dz } else { dx * dx + dz * dz }).sqrt() as f32 * 100.0).round();
        if in_water {
            p.exhaustion += 0.01 * cm * 0.01;
        } else if on_ground && cm > 0.0 && p.sprinting {
            p.exhaustion += 0.1 * cm * 0.01;
        }
    } else {
    if was_ground && !on_ground && dy > 0.0 {
        p.exhaustion += if p.sprinting { 0.8 } else { 0.2 };
    }
    let horiz = (dx * dx + dz * dz).sqrt();
    let cm = (horiz * 100.0).round();
    if in_water {
        p.exhaustion += 0.015 * (dx * dx + dy * dy + dz * dz).sqrt().mul_add(100.0, 0.0).round() as f32 * 0.01;
    } else if on_ground && cm > 0.0 {
        p.exhaustion += if p.sprinting { 0.099999994 } else { 0.01 } * cm as f32 * 0.01;
    }
    }
    if in_water || climbing {
        p.fall = 0.0;
        return;
    }
    if on_ground {
        if p.fall > 0.0 {
            // 슬라임 블록(165): 웅크리지 않으면 낙하 피해 없음 (ajy BlockSlime.onFallenUpon)
            if on_slime && !p.sneaking {
                p.fall = 0.0;
            } else {
                // pr.e(float, float) fall: ceil((거리 - 3 - 점프 강화) × 1)
                let jump_boost = crate::potion::amplifier(p.eid, 8).map(|amp| (amp + 1) as f32).unwrap_or(0.0);
                let d = (p.fall - 3.0 - jump_boost).ceil();
                p.fall = 0.0;
                if d > 0.0 {
                    let name = p.name.clone();
                    let key = if d > 4.0 { "death.fell.accident.generic" } else { "death.attack.fall" };
                    hurt(srv, i, d, &format!("{{\"translate\":\"{key}\",\"with\":[\"{name}\"]}}"), false);
                }
            }
        }
    } else if dy < 0.0 {
        p.fall -= dy as f32;
    }
}

/// 틱마다: 킵얼라이브, 허기(zr FoodStats.a), 무적 틱, 공허 피해, 먹기 끝
pub fn player_tick(srv: &mut Server, i: usize) {
    let tick = srv.tick;
    // ---- postfx ---- lf.t_() 180-191: 관전 카메라 대상이 죽거나 웅크리거나 관전 모드가 풀리면 자기 시점(S43)으로 되돌린다
    if let Some(tid) = srv.players[i].spectating {
        if !srv.players[i].spectator() || srv.players[i].sneaking || srv.players[i].dead {
            super::set_spectating(srv, i, None);
        } else if let Some((x, y, z)) = super::spectate_pos(srv, tid) {
            srv.players[i].x = x;
            srv.players[i].y = y;
            srv.players[i].z = z;
        } else {
            super::set_spectating(srv, i, None);
        }
    }
    // wm.k → aab.a (가방 속 지도) · lf.l 지도 보내기
    crate::map::player_tick(srv, i);
    {
        let p = &mut srv.players[i];
        if !p.joined {
            return;
        }
        // ---- s1165b ---- 1.16.5 ServerGamePacketListenerImpl.b() tick: `if (지금 ms − keepAliveTime ≥ 15000)` 새 킵얼라이브 (번호 = 지금 ms).
        // (정품은 답이 안 온 채 15 초가 또 지나면 disconnect.timeout — isrv 는 1.8 처럼 끊지 않음)
        if srv.props.ver == crate::ver::SrvVer::V1_16_5 {
            let now = crate::level::now_ms();
            if now - p.ka16_ms >= 15000 {
                p.ka16_ms = now;
                let id = now as i32;
                p.keepalive = Some((id, tick));
                let mut o = Out::id(0x00);
                o.varint(id);
                p.conn.send(o);
            }
        // lm.c(): 40 틱마다 새 킵얼라이브 (응답이 안 와도 다음 것을 보냄)
        } else if tick % 40 == 0 {
            let id = (tick as i32).wrapping_mul(7919);
            p.keepalive = Some((id, tick));
            let mut o = Out::id(0x00);
            o.varint(id);
            p.conn.send(o);
        }
        // isrvsec lm.c() 58-64: if (l > 0) l--; if (m > 0) m--; (채팅 도배·크리에이티브 버리기 세기)
        if p.chat_spam > 0 {
            p.chat_spam -= 1;
        }
        if p.drop_spam > 0 {
            p.drop_spam -= 1;
        }
        if p.hurt_time > 0 {
            p.hurt_time -= 1;
        }
        // lf.t_: this.bQ--
        p.spawn_invuln -= 1;
    }
    // lf.l() 첫 줄 this.c.a() — lg.a() updateBlockRemoving (dig.rs)
    crate::dig::tick(srv, i);
    if srv.players[i].dead {
        // ---- bug19 ---- 정품은 죽은 플레이어도 틱을 돈다: 1.16 aay.b() → aah.v_() → aqm.j()/k() aiStep 끝의 r() updateFallFlying
        // (1.12 pa.e() → oq.k_() → … → vp.n() 의 vp.r() 같음). 땅에 닿은 죽은 몸은 깃발 7 을 끄고 트래커가 자기에게도 보낸다.
        // 클라는 리스폰 때 옛 몸의 엔티티 데이터를 새 몸에 그대로 복사하므로(1.16 dwu.a(qp) ab().a(옛.ab().c()), 1.12 bib.a(int) 같음)
        // 여기서 안 끄면 리스폰 뒤에도 활공 자세가 남는다 (#19)
        if crate::v1122::combat::on(srv) {
            crate::v1122::elytra::tick(srv, i);
            crate::player_env::sync_meta(srv, i);
        }
        return;
    }
    // wn.t_ 잠 타이머 · 침대가 없어지거나 아침이면 깨움
    crate::sleep::player_tick(srv, i);
    // lf.l(): (W % 20) * 5 == 0 이면 exploreAllBiomes 진행
    srv.players[i].ticks_existed += 1;
    if srv.players[i].ticks_existed % 20 == 0 {
        crate::achievement::explore_tick(srv, i);
        // ---- fix12s-core ---- pr.onEntityUpdate 1220줄: W % 20 == 0 이면 bs().g() (전투 추적 비우기·S42 END_COMBAT)
        crate::combat_track::reset_check(srv, i);
    }
    // ---- fix12s-core ---- 1.12 vp.Y() onEntityUpdate 194~199줄 (살아 있을 때, 서버만): 발 칸(et(this))이 바뀌면 vp.b(et) → alm.a(서리 걷기, 발) > 0 이면 alr.a freezeNearby
    if crate::ver::current().v19() {
        let p = &srv.players[i];
        let bp = (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
        if bp != p.block_pos {
            srv.players[i].block_pos = bp;
            let lv = crate::enchant::level(srv.players[i].inv.armor[0].as_ref(), crate::enchant::FROST_WALKER);
            if lv > 0 && srv.players[i].mode != 3 {
                crate::v1122::block_tick::frost_walk(srv, i, lv);
            }
        }
    }
    // wn.onLivingUpdate 208-210: 살아 있으면 매 틱 playOneMinute·timeSinceDeath +1
    srv.add_stat(i, "stat.playOneMinute", 1);
    srv.add_stat(i, "stat.timeSinceDeath", 1);
    // ---- mob1165 ---- 1.16 bfw.j(): 안 자면 time_since_rest +1 (팬텀 생성 chu 가 본다). 1.16.5 서버만 — 1.8 에 없는 통계
    if crate::flat::on() && !srv.players[i].sleeping {
        srv.add_stat(i, "stat.timeSinceRest", 1);
    }
    // wn.g(0,0) 끝의 wn.k(s - d0, t - d1, u - d2): 이동 통계
    let (px, py, pz) = srv.players[i].stat_pos;
    let (x, y, z) = (srv.players[i].x, srv.players[i].y, srv.players[i].z);
    srv.players[i].stat_pos = (x, y, z);
    // 순간이동은 이동이 아니다 (lm.a: d15 - d14 > 100 이면 「너무 빨리 움직임」)
    if (x - px).powi(2) + (y - py).powi(2) + (z - pz).powi(2) <= 100.0 {
        movement_stats(srv, i, (x - px, y - py, z - pz));
    }
    // mv.a: 300틱마다 바뀐 통계 (mv: i - f > 300)
    if tick % 300 == 0 {
        srv.flush_stats(i);
    }
    crate::server::sync_equipment(srv, i);
    // ---- RTM-B ---- v5 `using` 아이템 (onUsingTick 훅·끝)
    #[cfg(feature = "mods")]
    let v5_using = crate::v5::srvitem::using_tick(srv, i);
    #[cfg(not(feature = "mods"))]
    let v5_using = false;
    // ---- s1122 ---- aed.B_: aE++ · 손 바뀜 ds() · 속성 동기화
    if crate::v1122::combat::on(srv) {
        crate::v1122::combat::player_tick(srv, i);
    }
    // 먹기 (32 틱)
    // ---- s1122 ---- 1.12.2 vp.cv updateActiveHand: 쓰는 손의 물건이 방패가 아니게 되면 resetActiveHand,
    // 방패는 72000 틱이 다 되면 끝 (ain 은 onItemUseFinish 가 없어 그냥 풀린다)
    let mut shield_use = false;
    if let Some(start) = srv.players[i].using.filter(|_| crate::v1122::combat::on(srv)) {
        let shield = crate::v1122::shield::active_stack(&srv.players[i]).is_some_and(|s| s.id == crate::v1122::shield::SHIELD);
        if shield {
            shield_use = true;
            if tick >= start + 72000 {
                srv.players[i].using = None;
                srv.players[i].v12.using_off = false;
            }
        }
    }
    if let Some(start) = srv.players[i].using.filter(|_| !shield_use && !v5_using) {
        // 활은 72000 틱 (놓을 때 C07 5 가 쏜다 — bow.rs). 칼도 72000 (aay.d) — 다 되면 aay.b 가 그대로 돌려주고 끝 (막기 풀림)
        let off = srv.players[i].v12.using_off;
        let held = if off {
            srv.players[i].inv.offhand.clone()
        } else {
            srv.players[i].inv.held_item().cloned()
        };
        if off && held.is_none() {
            srv.players[i].using = None;
            srv.players[i].v12.using_off = false;
        } else if crate::items::is_sword(held.as_ref().map(|h| h.id).unwrap_or(0)) {
            if tick >= start + crate::items::use_duration(held.as_ref()) {
                srv.players[i].using = None;
                srv.players[i].v12.using_off = false;
            }
        } else if crate::bow::ranged16::long_use(held.as_ref().map(|h| h.id).unwrap_or(0)) {
            // ---- bug1165 ---- 쇠뇌(useOnRelease)·삼지창(72000)은 32 틱 먹기 끝이 아님. 쇠뇌 장전 소리 (bkt onUseTick)
            crate::bow::ranged16::use_tick(srv, i, start);
        } else if tick >= start + 32 && held.as_ref().map(|h| h.id) != Some(261) {
            srv.players[i].using = None;
            srv.players[i].v12.using_off = false;
            if off {
                let h = srv.players[i].inv.held;
                let inv = &mut srv.players[i].inv;
                std::mem::swap(&mut inv.main[h], &mut inv.offhand);
                crate::items::finish_eating(srv, i);
                if i < srv.players.len() {
                    let inv = &mut srv.players[i].inv;
                    std::mem::swap(&mut inv.main[h], &mut inv.offhand);
                    srv.send_slot(i, 36 + h as i16);
                    srv.send_slot(i, 45);
                }
            } else {
                crate::items::finish_eating(srv, i);
            }
        }
    }
    // 공허 (pk.K 272: t < -64 이면 O() → pr.O() = a(ow.j, 4.0F)). 창작·관전도 맞는다 (ow.j 는 canHarmInCreative).
    // 무적 틱을 지우지 않는다 — 정품도 매 틱 부르지만 무적 10틱 동안 같은 4 는 튕겨서 10틱마다 4
    if srv.players[i].y < -64.0 {
        let name = srv.players[i].name.clone();
        hurt(srv, i, 4.0, &format!("{{\"translate\":\"death.attack.outOfWorld\",\"with\":[\"{name}\"]}}"), false);
    }
    // pr.K 137-143: 세계 경계 밖이면 ow.e(inWall) 피해 — max(1, floor(-(거리+버퍼) × 초당피해))
    if srv.players[i].mode != 1 && srv.players[i].mode != 3 && srv.players[i].health > 0.0 {
        let (x, z) = (srv.players[i].x, srv.players[i].z);
        // ams.a(aug): 플레이어 상자(0.6×1.8)가 경계 안쪽과 겹치나
        if !srv.border.intersects(x - 0.3, x + 0.3, z - 0.3, z + 0.3) {
            let d0 = srv.border.distance(x, z) + srv.border.buffer;
            if d0 < 0.0 {
                let dmg = ((-d0 * srv.border.damage).floor() as f32).max(1.0);
                let name = srv.players[i].name.clone();
                hurt(srv, i, dmg, &format!("{{\"translate\":\"death.attack.inWall\",\"with\":[\"{name}\"]}}"), false);
            }
        }
    }
    if srv.players[i].mode == 1 || srv.players[i].mode == 3 {
        srv.send_health(i);
        let meta = crate::player_env::sync_meta(srv, i);
        crate::attr_sync::flush(srv, i, meta);
        return;
    }
    let difficulty = srv.level.difficulty();
    let regen = srv.level.rule_bool("naturalRegeneration");
    let v12 = crate::v1122::combat::on(srv); // ---- s1122 ----
    let mut heal = 0.0f32;
    let mut starve = false;
    {
        let p = &mut srv.players[i];
        // zr.a(wn) onUpdate
        if p.exhaustion > 4.0 {
            p.exhaustion -= 4.0;
            if p.saturation > 0.0 {
                p.saturation = (p.saturation - 1.0).max(0.0);
            } else if difficulty != 0 {
                p.food = (p.food - 1).max(0);
            }
        }
        let max_hp = p.max_health();
        if v12 {
            // ---- s1122 ---- afp.a(aed): 포만 빠른 회복 · 느린 회복 소모 6.0
            let (h, st) = crate::v1122::combat::food_regen(p, regen, difficulty);
            heal = h;
            starve = st;
        } else if regen && p.food >= 18 && p.health > 0.0 && p.health < max_hp {
            p.food_timer += 1;
            if p.food_timer >= 80 {
                heal = 1.0;
                p.exhaustion += 3.0;
                p.food_timer = 0;
            }
        } else if p.food <= 0 {
            p.food_timer += 1;
            if p.food_timer >= 80 {
                if p.health > 10.0 || difficulty == 3 || (p.health > 1.0 && difficulty == 2) {
                    starve = true;
                }
                p.food_timer = 0;
            }
        } else {
            p.food_timer = 0;
        }
        // 평화로움: 체력·허기 저절로 (wn.m(): 20 틱마다 체력, 10 틱마다 허기)
        if difficulty == 0 {
            if p.health < max_hp && tick % 20 == 0 {
                heal = heal.max(1.0);
            }
            if p.food < 20 && tick % 10 == 0 {
                p.food += 1;
            }
        }
        if heal > 0.0 {
            p.health = (p.health + heal).min(max_hp);
        }
    }
    if starve {
        let name = srv.players[i].name.clone();
        hurt(srv, i, 1.0, &format!("{{\"translate\":\"death.attack.starve\",\"with\":[\"{name}\"]}}"), false);
    }
    // lf.a(ip): 체력+흡수가 바뀌면 health 목표 (auu.g) 를 ceil 로 맞춘다
    // lf.l(): bn() + bN() != bR — 체력 + 흡수
    let (hp, abs) = (srv.players[i].health, srv.players[i].absorption);
    let total = hp + abs;
    if total != srv.players[i].last_health_total {
        srv.players[i].last_health_total = total;
        let name = srv.players[i].name.clone();
        crate::scoreboard::on_health(srv, &name, hp, abs);
    }
    srv.send_health(i);
    let meta = crate::player_env::sync_meta(srv, i);
    crate::attr_sync::flush(srv, i, meta);
}

/// wn.k(double,double,double) addMovementStat — 물·사다리·땅·공중 분기와 100 곱하기 그대로.
/// 정품 서버 사본은 입력이 0 이라 이동량이 0 이지만, isrv 는 클라가 보고한 실제 이동량을 넣는다
/// (그래야 걷기/달리기 통계가 쌓인다 — 문서에 적은 차이).
/// wn.l(dx, dy, dz) addMountedMovementStat: 수레 minecartOneCm (+ 처음 칸에서 1000 칸 → onARail) · 보트 · 돼지 · 말
pub(super) fn riding_stats(srv: &mut Server, i: usize, d: (f64, f64, f64)) {
    let Some(v) = srv.players[i].vehicle else { return };
    let (dx, dy, dz) = d;
    let n = (((dx * dx + dy * dy + dz * dz) as f32).sqrt() * 100.0).round() as i32;
    if n <= 0 {
        return;
    }
    let (cart, boat) = crate::vehicle::with(|s| (s.carts.iter().any(|c| c.eid == v), s.boats.iter().any(|b| b.eid == v)));
    if cart {
        srv.add_stat(i, "stat.minecartOneCm", n);
        let p = &srv.players[i];
        let here = (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
        match p.rail_start {
            None => srv.players[i].rail_start = Some(here),
            Some(s) => {
                let d2 = ((s.0 - here.0) as f64).powi(2) + ((s.1 - here.1) as f64).powi(2) + ((s.2 - here.2) as f64).powi(2);
                if d2 >= 1_000_000.0 {
                    crate::achievement::trigger(srv, i, "onARail");
                }
            }
        }
    } else if boat {
        srv.add_stat(i, "stat.boatOneCm", n);
    } else if let Some(k) = srv.mobs.list.iter().find(|m| m.eid == v).map(|m| m.kind) {
        match k {
            crate::mob::Kind::Pig => srv.add_stat(i, "stat.pigOneCm", n),
            crate::mob::Kind::Horse => srv.add_stat(i, "stat.horseOneCm", n),
            _ => {}
        }
    }
}

pub(super) fn movement_stats(srv: &mut Server, i: usize, d: (f64, f64, f64)) {
    use crate::mob::blocks::MAT_WATER;
    let (px, py, pz, on_ground, sprinting, sneaking, vehicle) = {
        let p = &srv.players[i];
        (p.x, p.y, p.z, p.on_ground, p.sprinting, p.sneaking, p.vehicle.is_some())
    };
    if vehicle {
        riding_stats(srv, i, d);
        return;
    }
    // wn.t_: 안 타면 e = null
    srv.players[i].rail_start = None;
    let (dx, dy, dz) = d;
    let bb = crate::mob::phys::Aabb::new(px - 0.3, py, pz - 0.3, px + 0.3, py + 1.8, pz + 0.3);
    let in_water = crate::mob::phys::is_material_in_bb(&srv.world, &bb, MAT_WATER);
    let swimming = crate::mob::phys::is_material_in_bb(&srv.world, &bb.grow(0.0, -0.4, 0.0).shrink(0.001, 0.001, 0.001), MAT_WATER);
    let r = |v: f64| (v * 100.0).round() as i32;
    if in_water {
        let n = r((dx * dx + dy * dy + dz * dz).sqrt());
        if n > 0 {
            srv.add_stat(i, "stat.diveOneCm", n);
        }
    } else if swimming {
        let n = r((dx * dx + dz * dz).sqrt());
        if n > 0 {
            srv.add_stat(i, "stat.swimOneCm", n);
        }
    } else if on_ground {
        let n = r((dx * dx + dz * dz).sqrt());
        if n > 0 {
            srv.add_stat(i, "stat.walkOneCm", n);
            if sprinting {
                srv.add_stat(i, "stat.sprintOneCm", n);
            } else if sneaking {
                srv.add_stat(i, "stat.crouchOneCm", n);
            }
        }
    } else {
        let n = r((dx * dx + dz * dz).sqrt());
        if n > 25 {
            srv.add_stat(i, "stat.flyOneCm", n);
        }
    }
}

#[cfg(test)]
mod riding_stat_tests {
    use crate::nbt::{Compound, Tag};

    #[test]
    fn minecart_distance_stat_and_on_a_rail_after_1000_blocks() {
        let mut s = crate::randtick::tests::overworld("ride-stat");
        std::mem::forget(crate::randtick::tests::add_player(&mut s, 0.5, 4.0, 0.5));
        let mut c = Compound::new();
        c.set("id", Tag::Str("MinecartRideable".into()));
        c.set("Pos", Tag::doubles(&[0.5, 4.0, 0.5]));
        let eid = crate::vehicle::load_tag(&mut s, &c).expect("수레");
        s.players[0].vehicle = Some(eid);
        s.players[0].stats.insert("achievement.acquireIron".into(), 1);
        // 첫 이동: 3 칸 → 300 cm, 시작 칸을 적음
        super::movement_stats(&mut s, 0, (3.0, 0.0, 0.0));
        assert_eq!(crate::stats::get(&s.players[0].stats, "stat.minecartOneCm"), 300);
        assert_eq!(s.players[0].rail_start, Some((0, 4, 0)));
        // 999 칸 떨어진 곳: 아직
        s.players[0].x = 999.5;
        super::movement_stats(&mut s, 0, (1.0, 0.0, 0.0));
        assert_eq!(crate::stats::get(&s.players[0].stats, "achievement.onARail"), 0);
        s.players[0].x = 1000.5;
        super::movement_stats(&mut s, 0, (1.0, 0.0, 0.0));
        assert_eq!(crate::stats::get(&s.players[0].stats, "achievement.onARail"), 1);
        // 내리면 시작 칸을 잊음
        s.players[0].vehicle = None;
        super::movement_stats(&mut s, 0, (0.0, 0.0, 0.0));
        assert_eq!(s.players[0].rail_start, None);
    }
}
