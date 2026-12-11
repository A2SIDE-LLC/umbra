//! 폭발 (정품 adi Explosion.a doExplosionA / b doExplosionB, WorldServer.a newExplosion → S27).
//! 크리퍼·TNT·TNT 수레·위더 해골·화염구·엔더 수정이 부른다. `by` = 폭발을 일으킨 엔티티 (화염구·수정은 None).
//! 불 놓기·떨어진 아이템 부수기는 아직 없음 (docs/lanes/rs-mobs.md).

use super::ai::ray_blocked;
use super::blocks::floor;
use super::phys::{Aabb, DVec3};
use super::rand::JRand;
use super::resist::explosion_resist;
use crate::proto::Out;
use crate::server::Server;

/// adi.a doExplosionA 의 블록 부분: 16×16×16 겉면 광선
pub fn affected(w: &crate::world::World, rng: &mut JRand, x: f64, y: f64, z: f64, size: f32) -> Vec<(i32, i32, i32)> {
    let mut set = std::collections::HashSet::new();
    let mut order = Vec::new();
    for j in 0..16 {
        for k in 0..16 {
            for l in 0..16 {
                if !(j == 0 || j == 15 || k == 0 || k == 15 || l == 0 || l == 15) {
                    continue;
                }
                let mut d0 = (j as f32 / 15.0 * 2.0 - 1.0) as f64;
                let mut d1 = (k as f32 / 15.0 * 2.0 - 1.0) as f64;
                let mut d2 = (l as f32 / 15.0 * 2.0 - 1.0) as f64;
                let d3 = (d0 * d0 + d1 * d1 + d2 * d2).sqrt();
                d0 /= d3;
                d1 /= d3;
                d2 /= d3;
                let mut f = size * (0.7 + rng.next_float() * 0.6);
                let (mut d4, mut d6, mut d8) = (x, y, z);
                while f > 0.0 {
                    let p = (floor(d4), floor(d6), floor(d8));
                    let st = if (0..256).contains(&p.1) { w.get(p.0, p.1, p.2) } else { 0 };
                    let id = st >> 4;
                    if id != 0 {
                        f -= (explosion_resist(id) + 0.3) * 0.3;
                    }
                    if f > 0.0 && set.insert(p) {
                        order.push(p);
                    }
                    d4 += d0 * 0.3f32 as f64;
                    d6 += d1 * 0.3f32 as f64;
                    d8 += d2 * 0.3f32 as f64;
                    f -= 0.22500001;
                }
            }
        }
    }
    order
}

/// adm.a(aui, aug) getBlockDensity: 상자 안 격자점에서 폭발 중심까지 막히지 않은 비율
pub fn density(c: &super::Ctx, v: DVec3, bb: &Aabb) -> f32 {
    let d0 = 1.0 / ((bb.max.x - bb.min.x) * 2.0 + 1.0);
    let d1 = 1.0 / ((bb.max.y - bb.min.y) * 2.0 + 1.0);
    let d2 = 1.0 / ((bb.max.z - bb.min.z) * 2.0 + 1.0);
    let d3 = (1.0 - (1.0 / d0).floor() * d0) / 2.0;
    let d4 = (1.0 - (1.0 / d2).floor() * d2) / 2.0;
    if d0 < 0.0 || d1 < 0.0 || d2 < 0.0 {
        return 0.0;
    }
    let (mut i, mut j) = (0, 0);
    let mut f = 0.0f32;
    while f as f64 <= 1.0 {
        let mut f1 = 0.0f32;
        while f1 as f64 <= 1.0 {
            let mut f2 = 0.0f32;
            while f2 as f64 <= 1.0 {
                let d5 = bb.min.x + (bb.max.x - bb.min.x) * f as f64;
                let d6 = bb.min.y + (bb.max.y - bb.min.y) * f1 as f64;
                let d7 = bb.min.z + (bb.max.z - bb.min.z) * f2 as f64;
                if !ray_blocked(c, DVec3::new(d5 + d3, d6, d7 + d4), v) {
                    i += 1;
                }
                j += 1;
                f2 = (f2 as f64 + d2) as f32;
            }
            f1 = (f1 as f64 + d1) as f32;
        }
        f = (f as f64 + d0) as f32;
    }
    i as f32 / j as f32
}

/// 크리퍼 폭발 전체: 블록 → 엔티티 피해·밀기 → 소리 → 블록 부수기 → S27
/// 터진 칸 목록을 돌려준다 (화염구의 isFlaming 불 놓기용)
/// `by` = 폭발을 일으킨 엔티티 (adi 의 this.h). 정품은 화염구·엔더 수정 폭발을 `null` 로 만든다
/// (wu.a: `this.o.a(null, …)`, uf.a: `this.o.a(null, …)`) — 그때는 죽음 메시지가 generic 이고 넉백이 없다.
pub fn explode(srv: &mut Server, by: Option<i32>, x: f64, y: f64, z: f64, size: f32, grief: bool) -> Vec<(i32, i32, i32)> {
    let owner = by.filter(|&e| is_living(srv, e));
    explode_full(srv, by, owner, x, y, z, size, false, grief)
}

/// isFlaming 지원 폭발 (침대·가스트 화염구 등: 터진 빈 칸 아래가 꽉 찬 블록이면 1/3 확률로 불)
#[allow(clippy::too_many_arguments)]
pub fn explode_flaming(srv: &mut Server, by: Option<i32>, x: f64, y: f64, z: f64, size: f32, flaming: bool, grief: bool) -> Vec<(i32, i32, i32)> {
    let owner = by.filter(|&e| is_living(srv, e));
    explode_full(srv, by, owner, x, y, z, size, flaming, grief)
}

/// ---- engfix ---- `by` 가 산 것(pr EntityLivingBase — 몹·플레이어)인가. adi.c() 의 `this.h instanceof pr` 갈래
fn is_living(srv: &Server, eid: i32) -> bool {
    srv.mobs.list.iter().any(|m| m.eid == eid && !m.removed) || srv.players.iter().any(|p| p.eid == eid && !p.dead)
}

/// [`explode`] 에 주인(adi.c() getExplosivePlacedBy)을 따로 준다: 불붙은 TNT 는 vj.j() 점화자(tnt.rs), 나머지는 [`explode`] 가
/// `by` 가 산 것이면 그것·아니면 None 으로 채운다 (정품 adi.c(): null → null, vj → vj.j(), pr → 그것, 그 밖 → null).
/// EXPLOSION 사건 0 번·연쇄 TNT(ake.a(adm,cj,adi) 의 `new vj(…, adi.c())`) 점화자가 이 값이다
#[allow(clippy::too_many_arguments)]
pub fn explode_owned(srv: &mut Server, by: Option<i32>, owner: Option<i32>, x: f64, y: f64, z: f64, size: f32, grief: bool) -> Vec<(i32, i32, i32)> {
    explode_full(srv, by, owner, x, y, z, size, false, grief)
}

#[allow(clippy::too_many_arguments)]
fn explode_full(srv: &mut Server, by: Option<i32>, owner: Option<i32>, x: f64, y: f64, z: f64, size: f32, flaming: bool, grief: bool) -> Vec<(i32, i32, i32)> {
    let mut rng = JRand::new(srv.mobs.rng().next_long());
    #[allow(unused_mut)]
    let mut blocks = affected(&srv.world, &mut rng, x, y, z, size);
    // ---- mods v6 서버 ---- EXPLOSION PRE (doExplosionA 의 칸 목록 뒤, 엔티티 피해 앞): 막으면 폭발 전체가 없다 (피해·소리·S27 없음 —
    // 정품에서 폭발이 안 일어난 것과 같음). 고치기: 칸 목록(부분집합) · 5 grief(0 이면 블록 그대로, 엔티티 피해는 그대로)
    let mut grief = grief;
    let mut post_ev: Option<crate::v5::event::Event> = None;
    let boom = crate::v5::event::take_boom(srv, by);
    if crate::v5::event::wants(srv, crate::v5::event::kind::EXPLOSION, crate::v5::event::PRE | crate::v5::event::POST) {
        // 0 = 주인 (adi.c() getExplosivePlacedBy — 사건 동안 살아 있는 번호), 6 = 폭발을 일으킨 엔티티 그 자체 (adi.h exploder: TNT·크리퍼·수레·해골, 없으면 −1)
        let nums = vec![owner.unwrap_or(-1) as f64, x, y, z, size as f64, grief as i32 as f64, by.unwrap_or(-1) as f64];
        let mut ev = crate::v5::event::Event::pre(crate::v5::event::kind::EXPLOSION, nums).muts(1 << 5, false, true).with_data(boom);
        ev.list = blocks.clone();
        if crate::v5::event::wants(srv, crate::v5::event::kind::EXPLOSION, crate::v5::event::PRE) {
            let (stop, e2) = crate::v5::event::pre(srv, ev);
            if stop {
                return Vec::new();
            }
            ev = e2;
            grief = ev.num(5) != 0.0;
            blocks = std::mem::take(&mut ev.list);
            ev.list = blocks.clone();
        }
        if crate::v5::event::wants(srv, crate::v5::event::kind::EXPLOSION, crate::v5::event::POST) {
            post_ev = Some(ev.to_post());
        }
    }
    let f3 = (size * 2.0) as f64;
    let area = Aabb::new((x - f3 - 1.0).floor(), (y - f3 - 1.0).floor(), (z - f3 - 1.0).floor(), (x + f3 + 1.0).floor(), (y + f3 + 1.0).floor(), (z + f3 + 1.0).floor());
    let center = DVec3::new(x, y, z);
    // acr.a(pk, double) EnchantmentProtection.func_92092_a 가 읽는 폭발 보호(aci.f, id 3) 단계:
    // ack.a(aci, zx[]) = 갑옷 칸 가운데 그 인챈트의 「가장 높은」 단계 (합이 아니다)
    let blast: std::collections::HashMap<i32, i32> = {
        let mut m = std::collections::HashMap::new();
        for p in &srv.players {
            m.insert(p.eid, armor_blast(&p.inv.armor));
        }
        for e in &srv.mobs.list {
            m.insert(e.eid, armor_blast(&e.equipment[1..]));
        }
        m
    };
    // pk.aW() isImmuneToExplosions: 위더는 소환 무적(ax()) 동안 폭발에 안 밀리고 안 맞는다 (um.aW)
    let immune: std::collections::HashSet<i32> = srv
        .mobs
        .list
        .iter()
        .filter(|m| matches!(&m.x, super::Extra::Wither(w) if w.invul > 0))
        .map(|m| m.eid)
        .collect();
    // 엔티티 (몹·플레이어) 의 피해·밀기 계산 (세계 읽기만)
    let ents = super::living::snapshot(srv);
    struct Hit {
        eid: i32,
        player: bool,
        dmg: f32,
        /// 밀기 방향 단위벡터
        dir: DVec3,
        /// (1 - 거리) × getBlockDensity — S27 플레이어 속도에 그대로 들어가는 값
        d10: f64,
        /// acr.a 로 폭발 보호만큼 줄인 밀기 크기 (엔티티 속도에 들어가는 값)
        prot: f64,
    }
    let mut hits: Vec<Hit> = Vec::new();
    let mut orb_hits: Vec<(i32, f32, (f64, f64, f64))> = Vec::new();
    let mut item_hits: Vec<(i32, i32)> = Vec::new();
    let end_hits;
    {
        let c = super::living::ctx(srv, &ents);
        // 드래곤 조각·엔더 수정 (rs-dim end.rs)
        end_hits = crate::end::explosion_targets(srv, &c, center, f3, &area, by);
        // 떨어진 아이템 (uz EntityItem, 0.25×0.25): 무적·네더의 별(399) 제외, 폭발 피해로 체력 깎고 0 이하면 제거
        for e in &srv.entities {
            if e.removed || e.base.boolean("Invulnerable") {
                continue;
            }
            let crate::entity::Kind::Item { item, .. } = &e.kind else { continue };
            if item.id == 399 {
                continue;
            }
            let bb = Aabb::new(e.x - 0.125, e.y, e.z - 0.125, e.x + 0.125, e.y + 0.25, e.z + 0.125);
            if !bb.intersects(&area) {
                continue;
            }
            let pos = DVec3::new(e.x, e.y, e.z);
            let d = super::dist_sq(pos, center).sqrt() / f3;
            if d > 1.0 {
                continue;
            }
            let d14 = density(&c, center, &bb) as f64;
            let d10 = (1.0 - d) * d14;
            let dmg = ((d10 * d10 + d10) / 2.0 * 8.0 * f3 + 1.0) as i32;
            if dmg > 0 {
                item_hits.push((e.eid, dmg));
            }
        }
        // ---- eng4 ---- 경험치 구슬 (pp 0.5×0.5, 눈 0.85×0.5): adi.a 같은 식으로 pp.a(ow 폭발, 피해) + 밀기 (acr.a 는 pr 아니면 d10 그대로)
        for (eid, p) in crate::xp::orbs_for_explosion() {
            let bb = Aabb::new(p.0 - 0.25, p.1, p.2 - 0.25, p.0 + 0.25, p.1 + 0.5, p.2 + 0.25);
            if !bb.intersects(&area) {
                continue;
            }
            let pos = DVec3::new(p.0, p.1, p.2);
            let d = super::dist_sq(pos, center).sqrt() / f3;
            if d > 1.0 {
                continue;
            }
            let (mut d5, mut d7, mut d9) = (p.0 - x, p.1 + 0.425f32 as f64 - y, p.2 - z);
            let d13 = (d5 * d5 + d7 * d7 + d9 * d9).sqrt();
            if d13 == 0.0 {
                continue;
            }
            d5 /= d13;
            d7 /= d13;
            d9 /= d13;
            let d14 = density(&c, center, &bb) as f64;
            let d10 = (1.0 - d) * d14;
            let dmg = ((d10 * d10 + d10) / 2.0 * 8.0 * f3 + 1.0) as i32 as f32;
            orb_hits.push((eid, dmg, (d5 * d10, d7 * d10, d9 * d10)));
        }
        for e in ents.iter() {
            if Some(e.eid) == by || immune.contains(&e.eid) || !e.alive || !e.bb.intersects(&area) {
                continue;
            }
            let d = super::dist_sq(e.pos, center).sqrt() / f3;
            if d > 1.0 {
                continue;
            }
            let (mut d5, mut d7, mut d9) = (e.pos.x - x, e.pos.y + e.eye - y, e.pos.z - z);
            let d13 = (d5 * d5 + d7 * d7 + d9 * d9).sqrt();
            if d13 == 0.0 {
                continue;
            }
            d5 /= d13;
            d7 /= d13;
            d9 /= d13;
            let d14 = density(&c, center, &e.bb) as f64;
            let d10 = (1.0 - d) * d14;
            let dmg = ((d10 * d10 + d10) / 2.0 * 8.0 * f3 + 1.0) as i32 as f32;
            let prot = blast_factor(blast.get(&e.eid).copied().unwrap_or(0), d10);
            hits.push(Hit { eid: e.eid, player: e.player, dmg, dir: DVec3::new(d5, d7, d9), d10, prot });
        }
    }
    let mut knock: std::collections::HashMap<i32, DVec3> = Default::default();
    // 정품은 넉백(pr.a(pk,…) 의 ai=true)을 트래커가 틱 끝에 S12 로 보내고, 그 속도에는 밀기까지 들어 있다.
    // S27(밀기)이 먼저 도착해야 클라가 더하지 않으므로 여기 모아 두었다가 S27 뒤에 보낸다.
    let mut s12: Vec<(usize, DVec3)> = Vec::new();
    for h in hits {
        // adi.a 115-117행: 엔티티 속도에는 폭발 보호로 줄인 값이 들어간다
        let push = DVec3::new(h.dir.x * h.prot, h.dir.y * h.prot, h.dir.z * h.prot);
        if h.player {
            let Some(i) = srv.players.iter().position(|p| p.eid == h.eid) else { continue };
            let name = srv.players[i].name.clone();
            let killer = by.and_then(|b| srv.mobs.list.iter().find(|m| m.eid == b)).map(|m| m.kind.lang());
            let json = match killer {
                Some(k) => format!("{{\"translate\":\"death.attack.explosion.player\",\"with\":[\"{name}\",{{\"translate\":\"{k}\"}}]}}"),
                None => format!("{{\"translate\":\"death.attack.explosion\",\"with\":[\"{name}\"]}}"),
            };
            // wn.a(ow,float) 687-698행: ow.r() (isExplosion) 이면 난이도 배율, 0 이면 맞지 않는다
            let d = super::living::scale_for_difficulty(srv.level.difficulty(), h.dmg);
            let prev = srv.players[i].vel;
            let res = crate::tick::hurt_ex(srv, i, d, &json, true);
            // pr.a(ow,float) 639-648행: 맞았으면(flag) 때린 쪽 방향으로 넉백. ow.a(adi).j() 는 폭발을 일으킨 엔티티
            let mut v = prev;
            let mut knocked = false;
            if let (Some(true), Some(_)) = (res, by) {
                let mut r = JRand::new(srv.tick as i64 ^ h.eid as i64);
                v = crate::v1122::combat::player_hurt_knockback(srv, i, prev, center.x - srv.players[i].x, center.z - srv.players[i].z, &mut || r.next_double());
                knocked = true;
            }
            // adi.a 118-128행: 밀기는 맞았든 아니든 더하고, S27 에는 보호를 안 줄인 값(d10)을 넣는다
            v += push;
            srv.players[i].vel = v;
            if knocked {
                s12.push((i, v));
            }
            if !srv.players[i].creative() && !srv.players[i].spectator() {
                knock.insert(h.eid, DVec3::new(h.dir.x * h.d10, h.dir.y * h.d10, h.dir.z * h.d10));
            }
        } else {
            // 몹은 pr.a(ow,float) 에 0 피해 조건이 없고 난이도 배율도 없다. 넉백 방향은 폭발 자리(=일으킨 엔티티 자리)
            let from = by.map(|_| center);
            super::living::hurt_mob(srv, h.eid, h.dmg, super::living::Source::Explosion { by }, from, Some(push));
        }
    }
    // 매달린 엔티티 (그림·액자): un.a(ow 폭발) 로 부서짐
    crate::hanging::explosion(srv, (x, y, z), f3, &area);
    crate::armorstand::explosion(srv, (x, y, z), f3, &area);
    // ---- eng4 ---- 구슬: 맞고 (pp.a — 0 이하면 사라짐) 밀림
    for (eid, dmg, push) in orb_hits {
        crate::xp::hurt(srv, eid, dmg);
        crate::xp::push(eid, push);
    }
    for (eid, dmg) in end_hits {
        crate::end::hurt(srv, eid, dmg, crate::end::Src::Explosion);
    }
    if !item_hits.is_empty() {
        let mut gone = Vec::new();
        for (eid, dmg) in item_hits {
            if let Some(e) = srv.entities.iter_mut().find(|e| e.eid == eid && !e.removed) {
                e.health -= dmg;
                if e.health <= 0 {
                    e.removed = true;
                    gone.push(eid);
                }
            }
        }
        if !gone.is_empty() {
            srv.entities.retain(|e| !e.removed);
            let mut d = Out::id(0x13);
            d.varint(gone.len() as i32);
            for g in gone {
                d.varint(g);
            }
            srv.broadcast(d);
        }
    }
    // doExplosionB
    let pitch = (1.0 + (rng.next_float() - rng.next_float()) * 0.2) * 0.7;
    // ---- blk1165 ---- 1.16.5 brp.a(boolean): `if (level.isClientSide)` 일 때만 소리 — 서버는 안 보내고 클라가 폭발 패킷으로 낸다
    // (int1 K: 정품 1번, 우리 2번)
    if !crate::flat::on() {
        super::sound(srv, "random.explode", x, y, z, 4.0, pitch);
    }
    if grief {
        for &(bx, by_, bz) in &blocks {
            let st = srv.world.get(bx, by_, bz);
            let id = st >> 4;
            if id == 0 {
                continue;
            }
            // afh.a(adi) canDropFromExplosion: TNT 만 false
            if id != 46 && srv.level.rule_bool("doTileDrops") {
                let r = srv.rand();
                for it in crate::drops::drops(st, None, r) {
                    if rng.next_float() <= 1.0 / size {
                        crate::entity::spawn_item(srv, bx as f64 + 0.5, by_ as f64 + 0.5, bz as f64 + 0.5, it, true);
                    }
                }
            }
            crate::tile::remove(srv, bx, by_, bz);
            crate::tick::set_block(srv, bx, by_, bz, 0);
            // ---- engfix ---- ake.a(adm, cj, adi) onBlockDestroyedByExplosion: TNT 블록은 불붙은 TNT 로, 퓨즈 = nextInt(80/4) + 80/8,
            // 점화자 = 이 폭발의 주인 adi.c(). 예전엔 tnt.rs 가 TNT 폭발에만 다른 난수의 칸 목록으로 따로 이었다 (크리퍼·화염구는 안 이음)
            if id == 46 {
                let fuse = (srv.rand() % 20) as i32 + 10;
                crate::tnt::spawn(srv, bx as f64 + 0.5, by_ as f64, bz as f64 + 0.5, fuse, owner);
            }
        }
    }
    // adi.b(boolean) isFlaming: 터진 공기 칸 아래가 꽉 찬 블록이면 1/3 확률로 불(51)
    if flaming {
        for &(bx, by_, bz) in &blocks {
            if by_ > 0
                && srv.world.get(bx, by_, bz) >> 4 == 0
                && crate::block::row(srv.world.get(bx, by_ - 1, bz) >> 4).opaque_cube
                && rng.next_int_n(3) == 0
            {
                crate::tick::set_block(srv, bx, by_, bz, 51 << 4);
            }
        }
    }
    // S27 (64 칸 안 플레이어)
    for p in &srv.players {
        if !p.joined {
            continue;
        }
        let (dx, dy, dz) = (p.x - x, p.y - y, p.z - z);
        if dx * dx + dy * dy + dz * dz >= 4096.0 {
            continue;
        }
        let mut o = Out::id(0x27);
        o.f32(x as f32).f32(y as f32).f32(z as f32).f32(size);
        let list: &[(i32, i32, i32)] = if grief { &blocks } else { &[] };
        o.i32(list.len() as i32);
        let (ix, iy, iz) = (x as i32, y as i32, z as i32);
        for &(bx, by_, bz) in list {
            o.i8((bx - ix) as i8).i8((by_ - iy) as i8).i8((bz - iz) as i8);
        }
        let k = knock.get(&p.eid).copied().unwrap_or(DVec3::ZERO);
        o.f32(k.x as f32).f32(k.y as f32).f32(k.z as f32);
        p.conn.send(o);
    }
    // 넉백 S12 — 정품 트래커는 틱 끝에 보낸다 (S27 로 밀기를 더한 뒤 S12 가 속도를 덮어쓴다)
    for (i, v) in s12 {
        let c = |x: f64| (x.clamp(-3.9, 3.9) * 8000.0) as i16;
        let mut o = Out::id(0x12);
        o.varint(srv.players[i].eid).i16(c(v.x)).i16(c(v.y)).i16(c(v.z));
        srv.players[i].conn.send(o);
    }
    // ---- mods v6 서버 ---- EXPLOSION POST (정품 처리 뒤)
    if let Some(ev) = post_ev {
        crate::v5::event::fire(srv, ev);
    }
    if grief {
        blocks
    } else {
        Vec::new()
    }
}

/// ack.a(aci, zx[]) — 갑옷 칸들 가운데 그 인챈트의 가장 높은 단계
fn armor_blast(armor: &[Option<crate::proto::Item>]) -> i32 {
    armor.iter().flatten().map(|a| crate::enchant::level(Some(a), crate::enchant::BLAST_PROTECTION)).max().unwrap_or(0)
}

/// acr.a(pk, double) EnchantmentProtection.func_92092_a: 폭발 보호 단계 l 이면 d -= floor(d × (float)(l × 0.15F))
/// (바이트코드 dload_1 dload_1 iload_3 i2f ldc 0.15f fmul f2d dmul ns.c dsub — d 는 늘 1 이하라 정품에서도 사실상 안 줄어든다)
fn blast_factor(level: i32, d: f64) -> f64 {
    if level > 0 {
        d - (d * (level as f32 * 0.15f32) as f64).floor()
    } else {
        d
    }
}

#[cfg(test)]
mod tests {
    use crate::conn::Msg;

    fn add_player(srv: &mut crate::server::Server, x: f64, z: f64) -> (usize, std::sync::mpsc::Receiver<Msg>) {
        let (conn, rx) = crate::conn::Conn::test();
        let eid = 1 + srv.players.len() as i32;
        let mut p = crate::player::Player::new(eid, format!("p{eid}"), eid as u128, conn);
        p.joined = true;
        p.x = x;
        p.y = 4.0;
        p.z = z;
        p.on_ground = true;
        srv.players.push(p);
        (srv.players.len() - 1, rx)
    }

    fn f32_at(b: &[u8], i: usize) -> f32 {
        f32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
    }

    /// 받은 것 한꺼번에: S27 (중심, 힘, 터진 칸, 플레이어 속도) / S12 (vx, vy, vz) — 각각 마지막 것
    #[allow(clippy::type_complexity)]
    fn packets(rx: &std::sync::mpsc::Receiver<Msg>) -> (Option<((f32, f32, f32), f32, usize, (f32, f32, f32))>, Option<(f64, f64, f64)>) {
        let (mut ex, mut vel) = (None, None);
        while let Ok(Msg::Packet(b)) = rx.try_recv() {
            if b[0] == 0x27 {
                let center = (f32_at(&b, 1), f32_at(&b, 5), f32_at(&b, 9));
                let size = f32_at(&b, 13);
                let n = i32::from_be_bytes([b[17], b[18], b[19], b[20]]) as usize;
                let k = 21 + n * 3;
                ex = Some((center, size, n, (f32_at(&b, k), f32_at(&b, k + 4), f32_at(&b, k + 8))));
            } else if b[0] == 0x12 {
                let mut i = 1;
                while b[i] & 0x80 != 0 {
                    i += 1;
                }
                i += 1;
                let r = |j: usize| i16::from_be_bytes([b[j], b[j + 1]]) as f64 / 8000.0;
                vel = Some((r(i), r(i + 2), r(i + 4)));
            }
        }
        (ex, vel)
    }

    /// adi.a 의 손계산: 크리퍼 자리(0.5,4,0.5) 힘 2 (f3=4), 플레이어 (0.5,4,3.5) 3칸.
    /// 거리 3/4 = 0.75 → d10 = (1-0.75)×밀도 1 = 0.25. 피해 = (int)((0.0625+0.25)/2×8×4+1) = 6.
    /// 방향 = (0, 1.62, 3)/√11.6244 → 넉백 (0, 0.4, 0.4) (맞기 전 속도 0), 밀기 = 방향×0.25.
    fn expect_dir() -> (f64, f64) {
        let d = (1.62f64 * 1.62 + 9.0).sqrt();
        (1.62 / d, 3.0 / d)
    }

    #[test]
    fn explosion_pushes_and_knocks_player_with_vanilla_numbers() {
        let mut srv = crate::server::test_server("expl-kb", 2);
        let (i, rx) = add_player(&mut srv, 0.5, 3.5);
        let src = crate::mob::summon(&mut srv, crate::mob::Kind::Creeper, 0.5, 4.0, 0.5);
        super::explode(&mut srv, Some(src), 0.5, 4.0, 0.5, 2.0, false);
        // 피해 6 (보통 난이도는 배율 1), 맞음 상태
        assert_eq!(srv.players[i].health, 14.0, "체력");
        assert_eq!(srv.players[i].hurt_time, 20, "무적 틱");
        let (dy, dz) = expect_dir();
        // S27 플레이어 속도 = 밀기 (보호 없음) = 방향×0.25
        let (ex, vel) = packets(&rx);
        let (_, size, n, push) = ex.expect("S27");
        assert_eq!(size, 2.0);
        assert_eq!(n, 0, "grief=false 면 터진 칸 목록 없음");
        assert!(push.0.abs() < 1e-6, "x {}", push.0);
        assert!((push.1 as f64 - dy * 0.25).abs() < 1e-6, "y {} vs {}", push.1, dy * 0.25);
        assert!((push.2 as f64 - dz * 0.25).abs() < 1e-6, "z {} vs {}", push.2, dz * 0.25);
        // S12 = 넉백(0, 0.4, 0.4) + 밀기, 서버 속도에도 남는다
        let v = srv.players[i].vel;
        assert!((v.x).abs() < 1e-9 && (v.y - (0.4 + dy * 0.25)).abs() < 1e-6 && (v.z - (0.4 + dz * 0.25)).abs() < 1e-6, "vel {v:?}");
        let s = vel.expect("S12");
        assert!(s.0.abs() < 1e-4, "s12 x {}", s.0);
        assert!((s.1 - (0.4 + dy * 0.25)).abs() < 2e-4, "s12 y {} vs {}", s.1, 0.4 + dy * 0.25);
        assert!((s.2 - (0.4 + dz * 0.25)).abs() < 2e-4, "s12 z {} vs {}", s.2, 0.4 + dz * 0.25);
    }

    /// 폭발 보호 4 (acr.a: 0.25 − floor(0.25×0.6) = 0.25) 면 밀기가 그대로다 — 정품에서 d≤1 이면 보호가 밀기를 못 줄인다,
    /// S27 플레이어 속도에는 보호를 안 준 d10 = 0.25 가 그대로 들어간다 (adi.a 118-128행).
    #[test]
    fn blast_protection_scales_entity_velocity_but_not_s27() {
        let mut srv = crate::server::test_server("expl-prot", 2);
        let (i, rx) = add_player(&mut srv, 0.5, 3.5);
        let mut chest = crate::proto::Item::new(311, 1, 0);
        crate::enchant::add(&mut chest, crate::enchant::BLAST_PROTECTION, 4);
        srv.players[i].inv.armor[2] = Some(chest);
        let src = crate::mob::summon(&mut srv, crate::mob::Kind::Creeper, 0.5, 4.0, 0.5);
        super::explode(&mut srv, Some(src), 0.5, 4.0, 0.5, 2.0, false);
        let (dy, dz) = expect_dir();
        let (ex, vel) = packets(&rx);
        let (_, _, _, push) = ex.expect("S27");
        assert!((push.1 as f64 - dy * 0.25).abs() < 1e-6, "S27 은 보호 무시 y {}", push.1);
        let (vy, vz) = (0.4 + dy * 0.25, 0.4 + dz * 0.25);
        let v = srv.players[i].vel;
        assert!((v.y - vy).abs() < 1e-6 && (v.z - vz).abs() < 1e-6, "vel {v:?} vs ({vy}, {vz})");
        let s = vel.expect("S12");
        assert!((s.1 - vy).abs() < 2e-4 && (s.2 - vz).abs() < 2e-4, "s12 {s:?}");
    }

    /// 몹도 같은 식: 피해 6 (난이도 배율 없음), 넉백 (0, 0.4, 0.4) + 밀기 (방향×0.25)
    #[test]
    fn explosion_knocks_mob_back_with_vanilla_numbers() {
        let mut srv = crate::server::test_server("expl-mob", 2);
        let eid = crate::mob::summon(&mut srv, crate::mob::Kind::Cow, 0.5, 4.0, 3.5);
        let src = crate::mob::summon(&mut srv, crate::mob::Kind::Creeper, 0.5, 4.0, 0.5);
        super::explode(&mut srv, Some(src), 0.5, 4.0, 0.5, 2.0, false);
        let m = srv.mobs.list.iter().find(|m| m.eid == eid).expect("cow");
        assert_eq!(m.health, 4.0, "소 체력 10 - 6");
        // 방향은 「발 + 눈높이」에서 폭발 중심으로 — 눈높이는 종마다 다르다
        let eye = m.eye_height() as f64;
        let d = (eye * eye + 9.0).sqrt();
        let (dy, dz) = (eye / d, 3.0 / d);
        assert!((m.b.vel.y - (0.4 + dy * 0.25)).abs() < 1e-6, "vy {:?} vs {}", m.b.vel, 0.4 + dy * 0.25);
        assert!((m.b.vel.z - (0.4 + dz * 0.25)).abs() < 1e-6, "vz {:?} vs {}", m.b.vel, 0.4 + dz * 0.25);
    }

    /// 폭발을 일으킨 엔티티가 없으면(화염구·엔더 수정: ow.a(adi) 의 j() == null) 피해·밀기만 하고 넉백은 없다
    #[test]
    fn explosion_without_source_has_no_knockback() {
        let mut srv = crate::server::test_server("expl-none", 2);
        let (i, rx) = add_player(&mut srv, 0.5, 3.5);
        super::explode(&mut srv, None, 0.5, 4.0, 0.5, 2.0, false);
        assert_eq!(srv.players[i].health, 14.0, "피해는 그대로");
        let (dy, dz) = expect_dir();
        let v = srv.players[i].vel;
        assert!((v.y - dy * 0.25).abs() < 1e-6 && (v.z - dz * 0.25).abs() < 1e-6, "밀기만: {v:?}");
        assert!(packets(&rx).1.is_none(), "S12 없음");
    }
}
