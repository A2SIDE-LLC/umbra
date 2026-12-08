//! 좀비 마을 습격 (정품 tg VillageSiege — le.c 에서 마을 틱 바로 뒤 `this.d.a()`).
//! 밤이 되어 해 각도가 [0.5, 0.501] 에 드는 첫 틱에 1/10 확률로 습격 밤이 된다. 문 10개·주민 20명·마지막 문 추가 뒤 20틱이 넘은
//! 마을 옆(관전자 아닌 플레이어 기준 반경 1)에서 둘레 0.9 지점을 고르고, 3틱마다 좀비를 하나씩 20마리 내보낸다.
//! 좀비는 onInitialSpawn 뒤 주민 좀비를 끄고(we.m(false)) 정수 자리에 서며, 집 = 마을 중심·반지름(py.a(cj, int)).
//! 상태는 저장하지 않는다(정품도 tg 는 NBT 가 없다). 차원마다 하나 (village::Villages.siege).

use crate::mob::{self, Extra, Kind, Mob};
use crate::server::Server;

type Pos = (i32, i32, i32);

#[derive(Debug, Clone)]
pub struct Siege {
    /// tg.b hasSetupSiege
    setup: bool,
    /// tg.c siegeState (−1 처음, 0 낮, 1 습격 중, 2 오늘 밤 끝)
    pub state: i32,
    /// tg.d siegeCount (남은 좀비 수)
    pub count: i32,
    /// tg.e nextSpawnTime
    next: i32,
    /// tg.f theVillage (번호)
    village: Option<u32>,
    /// tg.g/h/i spawnX/Y/Z
    spot: Pos,
}

impl Default for Siege {
    fn default() -> Self {
        Siege { setup: false, state: -1, count: 0, next: 0, village: None, spot: (0, 0, 0) }
    }
}

/// adm.c(0) — 차원별 해 각도 (네더 anv = 0.5, 엔드 anu = 0.0)
fn celestial(srv: &Server) -> f32 {
    match srv.world.dim {
        -1 => 0.5,
        1 => 0.0,
        _ => mob::celestial_angle(srv.level.day_time()),
    }
}

/// tg.a() tick
pub fn tick(srv: &mut Server) {
    // adm.w isDaytime
    if srv.dims.here.weather.sky_sub < 4 {
        crate::village::get(srv).siege.state = 0;
        return;
    }
    let st = crate::village::get(srv).siege.state;
    if st == 2 {
        return;
    }
    if st == 0 {
        let f = celestial(srv);
        if !(0.5..=0.501).contains(&(f as f64)) {
            return;
        }
        let c = if srv.mobs.rng().next_int_n(10) == 0 { 1 } else { 2 };
        let s = &mut crate::village::get(srv).siege;
        s.state = c;
        s.setup = false;
        if c == 2 {
            return;
        }
    }
    if crate::village::get(srv).siege.state == -1 {
        return;
    }
    if !crate::village::get(srv).siege.setup {
        if !setup(srv) {
            return;
        }
        crate::village::get(srv).siege.setup = true;
    }
    let s = &mut crate::village::get(srv).siege;
    if s.next > 0 {
        s.next -= 1;
    } else {
        s.next = 2;
        if s.count > 0 {
            spawn_zombie(srv);
            crate::village::get(srv).siege.count -= 1;
        } else {
            s.state = 2;
        }
    }
}

/// tg.b() trySetupSiege
fn setup(srv: &mut Server) -> bool {
    let players: Vec<Pos> = srv.players.iter().filter(|p| p.joined && !p.spectator()).map(|p| (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32)).collect();
    for p in players {
        let vs = crate::village::get(srv);
        let Some(v) = vs.nearest(p, 1) else {
            vs.siege.village = None;
            continue;
        };
        let (id, center, radius) = (v.id, v.center, v.radius);
        let big = v.doors.len() >= 10 && v.since_door() >= 20 && v.pop >= 20;
        vs.siege.village = Some(id);
        if !big {
            continue;
        }
        let r = radius as f32;
        let mut blocked = false;
        let mut spot = (0, 0, 0);
        for _ in 0..10 {
            let a = srv.mobs.rng().next_float() * std::f32::consts::PI * 2.0;
            // (int)(ns.b(f) * r * 0.9) — float 곱 뒤 double 0.9
            let ox = ((mob::phys::mc_cos(a) * r) as f64 * 0.9) as i32;
            let oz = ((mob::phys::mc_sin(a) * r) as f64 * 0.9) as i32;
            spot = (center.0 + ox, center.1, center.2 + oz);
            blocked = crate::village::get(srv).list.iter().any(|o| o.id != id && o.contains(spot));
            if !blocked {
                break;
            }
        }
        crate::village::get(srv).siege.spot = spot;
        if blocked {
            return false;
        }
        if find_spot(srv, spot).is_some() {
            let s = &mut crate::village::get(srv).siege;
            s.next = 0;
            s.count = 20;
            return true;
        }
    }
    false
}

/// tg.a(cj) — 둘레 ±8·±3 안 10번, 마을 안 + 땅 위 스폰 가능
fn find_spot(srv: &mut Server, p: Pos) -> Option<Pos> {
    let id = crate::village::get(srv).siege.village?;
    for _ in 0..10 {
        let dx = srv.mobs.rng().next_int_n(16) - 8;
        let dy = srv.mobs.rng().next_int_n(6) - 3;
        let dz = srv.mobs.rng().next_int_n(16) - 8;
        let q = (p.0 + dx, p.1 + dy, p.2 + dz);
        let inside = crate::village::get(srv).list.iter().find(|v| v.id == id).map(|v| v.contains(q)).unwrap_or(false);
        if inside {
            let ents = [];
            let c = mob::living::ctx(srv, &ents);
            if mob::spawn::can_spawn_at(&c, q.0, q.1, q.2) {
                return Some(q);
            }
        }
    }
    None
}

/// tg.c() spawnZombie
fn spawn_zombie(srv: &mut Server) -> bool {
    let spot = crate::village::get(srv).siege.spot;
    let Some(q) = find_spot(srv, spot) else { return false };
    // new we(world): 아직 자리는 (0,0,0) — 정품도 E(new cj(we)) 를 원점에서 잰다
    let seed = srv.mobs.rng().next_long();
    let mut m = Mob::new(Kind::Zombie, 0.0, 0.0, 0.0, seed);
    mob::spawn::on_initial_spawn(srv, &mut m);
    // we.m(false) setVillager
    if let Extra::Zombie { kind, .. } = &mut m.x {
        if *kind == crate::mob::ZombieKind::Villager {
            *kind = crate::mob::ZombieKind::Plain;
        }
    }
    m.meta_dirty = true;
    let yaw = srv.mobs.rng().next_float() * 360.0;
    m.place(q.0 as f64, q.1 as f64, q.2 as f64, yaw, 0.0);
    if let Some(id) = crate::village::get(srv).siege.village {
        if let Some(v) = crate::village::get(srv).list.iter().find(|v| v.id == id) {
            m.home = Some((v.center, v.radius as f32));
        }
    }
    mob::add(srv, m);
    true
}

#[cfg(test)]
mod tests;
