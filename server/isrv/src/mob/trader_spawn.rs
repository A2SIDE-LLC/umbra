//! ---- isrv165 ---- Vanilla 1.16.5 WanderingTraderSpawner (bfq).
//!
//! Ticks every 1200 ticks on a 24000-tick cycle in 1.16.5 Overworld (dim 0).
//! Spawn chance starts at 25/1000 (2.5%) and increments by +25 (up to 75/1000)
//! on each failed cycle, resetting to 25/1000 on success. When triggered, spawns
//! 1 `WanderingTrader` + 2 leashed `TraderLlama`s within 48 blocks of a random
//! eligible player if no `WanderingTrader` is already nearby.

use std::cell::RefCell;

use super::kinds::Kind;
use super::m16::N16;
use crate::server::Server;

pub const TICK_INTERVAL: i32 = 1200;
pub const SPAWN_DELAY_DEFAULT: i32 = 24000;
pub const MIN_CHANCE: i32 = 25;
pub const MAX_CHANCE: i32 = 75;
pub const CHANCE_STEP: i32 = 25;
pub const SPAWN_RADIUS: i32 = 48;
const EXISTING_RADIUS_SQ: f64 = 128.0 * 128.0;

#[derive(Debug, Clone)]
pub struct TraderSpawner {
    pub tick_delay: i32,
    pub spawn_delay: i32,
    pub spawn_chance: i32,
}

impl Default for TraderSpawner {
    fn default() -> Self {
        Self::new()
    }
}

impl TraderSpawner {
    pub const fn new() -> Self {
        Self {
            tick_delay: TICK_INTERVAL,
            spawn_delay: SPAWN_DELAY_DEFAULT,
            spawn_chance: MIN_CHANCE,
        }
    }

    /// Advances the spawner by 1 server tick. Returns number of mobs spawned (0 or 3).
    pub fn step(&mut self, srv: &mut Server) -> i32 {
        self.tick_delay -= 1;
        if self.tick_delay > 0 {
            return 0;
        }
        self.tick_delay = TICK_INTERVAL;
        self.spawn_delay -= TICK_INTERVAL;
        if self.spawn_delay > 0 {
            return 0;
        }
        self.spawn_delay = SPAWN_DELAY_DEFAULT;
        let chance = self.spawn_chance;
        self.spawn_chance = (self.spawn_chance + CHANCE_STEP).min(MAX_CHANCE);
        // Combined vanilla probability: (chance / 100) * (1 / 10) = chance / 1000.
        if srv.mobs.rng().next_int_n(1000) >= chance {
            return 0;
        }
        let spawned = try_spawn(srv);
        if spawned > 0 {
            self.spawn_chance = MIN_CHANCE;
        }
        spawned
    }
}

thread_local! {
    static SPAWNER: RefCell<TraderSpawner> = const { RefCell::new(TraderSpawner::new()) };
}

/// Entry point called from `mob::spawn::tick_spawning`.
pub fn tick(srv: &mut Server) -> i32 {
    if !crate::flat::on()
        || srv.world.dim != 0
        || srv.level.rule("doTraderSpawning") == "false"
        || !srv.level.rule_bool("doMobSpawning")
    {
        return 0;
    }
    SPAWNER.with(|s| s.borrow_mut().step(srv))
}

/// Attempts to spawn 1 WanderingTrader + 2 leashed TraderLlamas within 48 blocks
/// of a random eligible player. Returns the number of mobs spawned (0 on failure).
pub fn try_spawn(srv: &mut Server) -> i32 {
    let eligible: Vec<(f64, f64, f64)> = srv
        .players
        .iter()
        .filter(|p| p.joined && !p.spectator() && !p.dead)
        .map(|p| (p.x, p.y, p.z))
        .collect();
    if eligible.is_empty() {
        return 0;
    }
    let idx = srv.mobs.rng().next_int_n(eligible.len() as i32) as usize;
    let (px, _py, pz) = eligible[idx];

    // Do not spawn if another WanderingTrader is already nearby.
    let has_nearby = srv.mobs.list.iter().any(|m| {
        if m.removed || m.kind != Kind::M16(N16::WanderingTrader) {
            return false;
        }
        let dx = m.b.pos.x - px;
        let dz = m.b.pos.z - pz;
        dx * dx + dz * dz <= EXISTING_RADIUS_SQ
    });
    if has_nearby {
        return 0;
    }

    let Some((sx, sy, sz)) = find_spawn_pos(srv, px.floor() as i32, pz.floor() as i32, SPAWN_RADIUS) else {
        return 0;
    };

    let trader_eid = super::summon(srv, Kind::M16(N16::WanderingTrader), sx as f64 + 0.5, sy as f64, sz as f64 + 0.5);
    let mut total = 1;
    for _ in 0..2 {
        let (lx, ly, lz) = find_spawn_pos(srv, sx, sz, 4).unwrap_or((sx, sy, sz));
        let llama_eid = super::summon(srv, Kind::M16(N16::TraderLlama), lx as f64 + 0.5, ly as f64, lz as f64 + 0.5);
        crate::lead::attach(srv, llama_eid, trader_eid, true);
        total += 1;
    }
    total
}

fn find_spawn_pos(srv: &mut Server, cx: i32, cz: i32, radius: i32) -> Option<(i32, i32, i32)> {
    let span = radius * 2 + 1;
    for _ in 0..10 {
        let dx = srv.mobs.rng().next_int_n(span) - radius;
        let dz = srv.mobs.rng().next_int_n(span) - radius;
        let x = cx + dx;
        let z = cz + dz;
        let Some(chunk) = srv.world.chunks.get(&(x >> 4, z >> 4)) else {
            continue;
        };
        let y = chunk.height[((z & 15) << 4 | (x & 15)) as usize];
        if valid_stand_spot(srv, x, y, z) {
            return Some((x, y, z));
        }
    }
    None
}

fn valid_stand_spot(srv: &Server, x: i32, y: i32, z: i32) -> bool {
    if !(1..=253).contains(&y) {
        return false;
    }
    let below = srv.world.get(x, y - 1, z) >> 4;
    let feet = srv.world.get(x, y, z) >> 4;
    let head = srv.world.get(x, y + 1, z) >> 4;
    let is_liquid = |id: u16| matches!(id, 8..=11);
    let passable = |id: u16| (id == 0 || !crate::block::row(id).solid) && !is_liquid(id);
    below != 0 && crate::block::row(below).solid && !is_liquid(below) && passable(feet) && passable(head)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with16<R>(f: impl FnOnce() -> R) -> R {
        crate::ver::set_current(crate::ver::SrvVer::V1_16_5);
        let r = f();
        crate::ver::set_current(crate::ver::SrvVer::V1_8_9);
        r
    }

    fn flat_overworld(tag: &str) -> Server {
        let mut srv = crate::server::test_server(tag, 1);
        srv.props.ver = crate::ver::SrvVer::V1_16_5;
        srv.world.dim = 0;
        // Ensure a 7x7 chunk area around (0, 0) is loaded with solid ground at y=3.
        for cx in -3..=3 {
            for cz in -3..=3 {
                srv.world.load_chunk(cx, cz);
            }
        }
        let (conn, rx) = crate::conn::Conn::test();
        std::mem::forget(rx);
        let mut p = crate::player::Player::new(1, "trader_tester".to_string(), 1, conn);
        p.joined = true;
        p.dead = false;
        p.x = 0.5;
        p.y = 4.0;
        p.z = 0.5;
        p.on_ground = true;
        srv.players.push(p);
        srv
    }

    #[test]
    fn chance_progression_and_cap() {
        with16(|| {
            let mut srv = flat_overworld("trader-chance");
            // Remove players so try_spawn always fails and chance increments deterministically.
            srv.players[0].joined = false;
            let mut sp = TraderSpawner::new();
            assert_eq!(sp.spawn_chance, 25);

            // Advance 1 full cycle (24000 ticks): 20 * 1200 ticks.
            for _ in 0..SPAWN_DELAY_DEFAULT {
                assert_eq!(sp.step(&mut srv), 0);
            }
            assert_eq!(sp.spawn_chance, 50, "first failed cycle increments 25 -> 50");

            for _ in 0..SPAWN_DELAY_DEFAULT {
                assert_eq!(sp.step(&mut srv), 0);
            }
            assert_eq!(sp.spawn_chance, 75, "second failed cycle increments 50 -> 75");

            for _ in 0..SPAWN_DELAY_DEFAULT {
                assert_eq!(sp.step(&mut srv), 0);
            }
            assert_eq!(sp.spawn_chance, 75, "chance caps at 75/1000");
        });
    }

    #[test]
    fn spawns_trader_and_two_leashed_llamas_within_48() {
        with16(|| {
            let mut srv = flat_overworld("trader-spawn");
            let spawned = try_spawn(&mut srv);
            assert_eq!(spawned, 3, "1 WanderingTrader + 2 TraderLlamas");

            let traders: Vec<_> = srv
                .mobs
                .list
                .iter()
                .filter(|m| !m.removed && m.kind == Kind::M16(N16::WanderingTrader))
                .collect();
            let llamas: Vec<_> = srv
                .mobs
                .list
                .iter()
                .filter(|m| !m.removed && m.kind == Kind::M16(N16::TraderLlama))
                .collect();
            assert_eq!(traders.len(), 1);
            assert_eq!(llamas.len(), 2);

            let trader = traders[0];
            assert!((trader.b.pos.x - 0.5).abs() <= 49.0 && (trader.b.pos.z - 0.5).abs() <= 49.0);
            for llama in llamas {
                assert!(llama.leashed, "TraderLlama should be leashed");
                assert_eq!(llama.leash, Some(trader.eid), "TraderLlama leashed to WanderingTrader");
            }

            // Second attempt must fail because an existing WanderingTrader is nearby.
            assert_eq!(try_spawn(&mut srv), 0);
        });
    }

    #[test]
    fn respects_dimension_and_gamerules() {
        with16(|| {
            let mut srv = flat_overworld("trader-rules");
            SPAWNER.with(|s| {
                let mut sp = s.borrow_mut();
                sp.tick_delay = 1;
                sp.spawn_delay = TICK_INTERVAL;
                sp.spawn_chance = 1000;
            });

            // Nether (dim -1) should not run trader spawner.
            srv.world.dim = -1;
            assert_eq!(tick(&mut srv), 0);

            // doTraderSpawning=false blocks spawning.
            srv.world.dim = 0;
            srv.level.set_rule("doTraderSpawning", "false");
            assert_eq!(tick(&mut srv), 0);

            // doMobSpawning=false blocks spawning.
            srv.level.set_rule("doTraderSpawning", "true");
            srv.level.set_rule("doMobSpawning", "false");
            assert_eq!(tick(&mut srv), 0);

            // Re-enable rules -> spawns and resets chance to 25.
            srv.level.set_rule("doMobSpawning", "true");
            assert_eq!(tick(&mut srv), 3);
            SPAWNER.with(|s| assert_eq!(s.borrow().spawn_chance, MIN_CHANCE));
        });
    }
}
