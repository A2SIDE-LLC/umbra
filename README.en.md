<p align="center"><img src="assets/logo.png" alt="Umbra" width="256"></p>

[日本語](README.md) | **English** | [한국어](README.ko.md)

# Umbra

**Umbra is a from-scratch Minecraft server written in Rust (no Java): 1.8.9 (protocol 47) by default, with 1.7.10, 1.12.2 and 1.16.5 modes, and it runs Veil mods (wasm) on the server side.**

You pick 1.7.10, 1.12.2 or 1.16.5 with `eklise-version` when starting the server. Server-side mods are wasm mods following the [Veil](https://github.com/A2SIDE-LLC/veil) spec, run with wasmtime. On the same runtime there are also **plugins** (`plugins/`), which are installed on the server only, in the same role as Bukkit/Spigot plugins.

Relationship to 月蝕 Eklise: Umbra grew up as the built-in, dedicated server of Eklise (a Minecraft 1.8.9 client written in Rust). **The client is separate and private**; this repository contains only the server. Vanilla clients can connect too (Umbra follows the vanilla protocol exactly).

> License: the server is AGPL-3.0 (with a mod exception); the SDK and examples are MIT or Apache-2.0. See [License](#license).

## Structure

| Path | Contents |
|---|---|
| `server/isrv` | Server core (crate `mc189-isrv`, internal name isrv) |
| `server/isrv-worldgen` | World generator that produces the same terrain as vanilla for the same seed (no external dependencies) |
| `data/` | Tables baked into the server at compile time (recipes, physics, sounds, etc. — see "Data" below) |
| `mods-sdk/`, `mods-examples/` | A copy of the Veil SDK used in tests and 13 example mods (including server plugin examples) (the tests build them to wasm) |
| `server/isrv/src/plugin/` | Server plugins (`serve … --plugins <folder>`) |

## Build and run

```sh
rustup target add wasm32-unknown-unknown   # The tests build the example mods as wasm
cargo build --release
cargo test --release
cargo run --release -p mc189-isrv --example serve   # Example server launcher (server/isrv/examples/serve.rs)
```

For `serve` arguments and settings (`server.properties` keys, `eklise-version`, online-mode, bind address), see `server/isrv/examples/serve.rs` and `server/isrv/src/props.rs`. online-mode is off by default and the bind address defaults to 127.0.0.1. When exposing the server to the internet, read `conn::Limits` and `perm.rs` in the code first, not the `docs` (the results of the hardening audit are in the table below).

## Implementation status

Legend: **Done** = code and tests exist · **Partial** = only partly done · **Not done** · **Unverified** = code exists but has not been checked on screen or compared with vanilla. "Evidence" refers to documentation paths in the original repository (a private monorepo); this repository contains only the code and tests. Statuses are based on the original `merge1112` branch (2026-12-11, commit `a24d9bec`), and some records lag behind the code (the original docs also note that "the code is ahead of the docs").

| Area | Status | Contents | Evidence |
|---|---|---|---|
| Protocol | Done | 1.8.9 (47) default; 1.7.10 (5), 1.12.2 (340) and 1.16.5 (754) are chosen per server via `eklise-version` (only clients of that version are accepted; no multi-version translation layer on one server). 1.12.2 is partial (some world structures and mobs are not implemented; see below) | docs/lanes/isrv-versions.md, isrv-v1122.md, v1710.md, isrv-v1165.md |
| 1.16.5 mode | Partial | The server's inside stays 1.8.9; packets are translated 1.12 → 1.16 on the way in and out. The 232 new block types and 280 new items of 1.13–1.16 use extended IDs. 1.16 world generation (Overworld and Nether, 79 biomes) is ported; against vanilla with the same seed, blocks match 99.12% (Overworld) and 99.80% (Nether), biomes 100%. Structures (mineshafts, villages, pillager outposts, bastions, ruined portals, nether fortresses, 3 temples, igloos, etc.), `/locate`, piglin bartering, bees, wandering traders, raids. Structure templates (.nbt) are not included; they are read at runtime from a vanilla 1.16.5 jar (see "Data"). The statistics screen, parts of the recipe book, the cartography table and a few others are unverified | isrv-v1165.md, wg1165.md, struct1165.md, isflat.md, gap1165.md, fin1165.md |
| Server plugins | Done | Runs wasm from `plugins/` on the server only (never sent to clients). Same runner and budgets as mods; plugins cannot register blocks or other content. Dependency-ordered loading, permission nodes, commands, events, scheduler, and a service API between plugins. Verified on 1.8.9 and 1.12.2; 1.7.10 and 1.16.5 are unverified | isplug.md |
| Login & encryption | Partial | online-mode implemented (hasJoined, RSA/AES-CFB8, vanilla UUIDs, skins, usercache), off by default. Tested only against a fake session server; **a round trip with the real Mojang servers is unverified** | docs/lanes/rs-online.md |
| World generation | Partial | Same terrain as vanilla for the same seed (Overworld, Nether, End; structures: mineshafts, villages, temples, strongholds, ocean monuments, nether fortresses). Most comparisons with vanilla match at 99.99%+; a few spots differ for reasons not yet found (e.g. 1.7 savanna and roofed forest trees) | docs/lanes/rsingle-gen.md, rs-dim.md, rs-popres.md |
| Chunks & persistence | Done | Anvil read/write, level.dat and playerdata, automatic save every 900 ticks (snapshot + worker); opens worlds created by the vanilla integrated server as-is and writes them back (81/81 blocks match) | rsingle.md, rs-perf2.md |
| Block updates | Done | Water and lava (including mixing), 49 random tick types, fire, redstone in general (repeaters, comparators, pistons, detectors, TNT, hoppers, etc.), scheduled tick storage, weather and lightning. Some notification ordering is approximate | rs-vanilla-gaps.md, rs-redstone.md, rs-piston.md, c1101-liquid.md |
| Mobs & AI | Done | 32 vanilla 1.8.9 mob types (including giant) + Nether/bosses (wither, guardian, elder guardian, Ender Dragon), horses, breeding, villager trading/villages/zombie sieges. Only some of the movement has been checked by eye in a game window | rs-mobs.md, rs-arrow.md, rs-boss.md, rs-trade.md, horse*.md |
| Combat | Done | 1.8.9 combat, knockback, criticals, arrows, fishing rods, snowballs, explosions. 1.12.2 mode implements 1.9 cooldown, sweep attacks, shields, off-hand, and elytra (the attack speed effect of Haste/Mining Fatigue, the team collision rule (`collisionRule`), entity cramming (`maxEntityCramming`), etc. are not implemented) | rs-srv-combat.md, rs-phys2.md, isrv-v1122.md |
| Items & crafting | Done | Inventory, crafting (373 + 8 special), furnace, brewing, enchanting, anvil, beacon, potions, experience, maps. Book signing (MC\|BEdit/BSign) is unverified | rs-craft.md, rs-vanilla-gaps.md |
| Dimensions | Done | Overworld, Nether, and End ticked at the same time, portals, Ender Dragon (End crystals, death, exit portal). Minecarts and boats cannot cross dimensions | rs-dim.md, endfix.md |
| Commands | Done | All 60 vanilla 1.8.9 commands (names match vanilla), command blocks and Minecarts with Command Block, scoreboard, teams, statistics, world border. Differences in one-command creation comparisons: 995 → 0 | rs-cmd.md, rs-cmds.md, rs-vanilla-gaps.md |
| Running Veil mods on the server | Done | Runs ABI v5, v6, and v7 server mods with wasmtime (blocks, items, mobs, commands, events, mod packets, containers, storage, bodies), with tick budgets and policies. This repository contains no approval keys or approval lists | mods-v5.md, mods-v6*.md, mods-v7.md |
| Performance | Done (measured) | Stable at 150 bots: MSPT p95 ≈ 43–48 ms, TPS 19.8–20 (Xeon 36-thread server, measured under load; vanilla server under the same conditions: 3.2 TPS). RSS 124–270 MB. Includes a comparison table against the vanilla 1.8.9 server. Measure on your own hardware | docs/lanes/rs-isrvscale.md, rs-mt.md, rs-perf2.md |
| Public server hardening | Partial | Audit assuming malicious clients (2026-11-15): fixes and tests for command injection via signs, op checks, long-distance movement, NBT/compression bombs, connection limits, packet limits, panic isolation, etc. Not every attack surface has been reviewed | docs/lanes/isrvsec.md |
| Known gaps & bugs | — | Some vanilla-only `server.properties` keys, mobs touching cacti and fire, building snow golems and iron golems, changing dimensions while riding a horse, raids (not in 1.8), 1.12.2 world structures, shulkers, and some 1.9+ mobs, book signing. A few things, such as lava mixing, have tests but have not been checked on screen. Some tests are flaky under load (`rs-flaky.md`) | rs-vanilla-gaps.md, isrv-v1122.md |

### Changes since the previous release (original `86e8ce2c` → `a24d9bec`, server code only)

- **1.16.5 mode** (table above): connection, chunks, new blocks and items, 1.16 world generation and structures, mobs, raids. Fixed while comparing side by side with the vanilla 1.16.5 client and server.
- **Server plugins** (table above): `server/isrv/src/plugin/`, `serve … --plugins <folder>`.
- Mod item variants: translation-key names, enchantment glint, lore lines, runtime item textures, legacy item aliases and entity container slot rules (`server/isrv/src/v5/item.rs`, `ctab.rs`, `entinv.rs`).
- More 1.12.2 mode work (command selectors, command blocks, containers, combat, etc.) and fixes on the 1.8.9 side.
- A per-commit list is not published (the original repository is private).

### Changes since first release (original `505eef44` → `86e8ce2c`, server code only)

- **Structural cleanup (behavior unchanged)**: Split `server/isrv/src/server.rs` into 11 modules under `server/` (boot, chunks, control, info, play, run, save, send, session, stats, wire), and `tick.rs` into 7 under `tick/` (sched, update, liquid, mine, use_block, damage, player). The 1.12-only block ticks were moved to `v1122/block_tick.rs`. The zombie/skeleton variant bool fields were replaced with `ZombieKind`/`SkeletonKind` enums.
- **1.12 block IDs**: Gathered 207, 208, 213, 218, 219..=234, 252 (beetroots, grass path, magma block, observer, shulker box, concrete powder) into `v1122::blocks` constants. Values unchanged.
- **1.12 mobs**: Changed the shulker default color from 16 to 10 (purple), matching the vanilla default. Zombie villager professions (metadata 16, NBT `Profession`) — on the 1.12.2 server only, chosen at first spawn; a villager keeps its profession when infected and gets it back when cured. Fixed a double-borrow panic in `retype_1122`. Both are verified by tests only; they have not been compared against a vanilla client on screen.
- **Flush packet replies immediately**: Flush to the players of that dimension right after processing an incoming packet (previously they were held until the end of the world tick, so bow release → arrow spawn was delayed). Instrumented test `tests/bow_latency.rs`: measured in the original repository on a busy server, the average went from 56 ms to 27 ms. It has not been measured side by side with a vanilla server under the same conditions. This test can exceed its threshold depending on load.
- **Umbra name**: The server brand (`MC|Brand`, the text shown on the F3 screen) is now `Umbra`. The internal crate/module name stays `isrv`.
- The fix to the Ender Dragon death animation (beam, dissolve, explosion) is a **client-side change** and is not in this repository. The server's dragon behavior is unchanged.

### Tests removed from this repository

The original had unit/integration tests that load private mods (such as a ported rail mod example) to test the server. That mod is not in this repository, so the corresponding tests (`rtm*`, `v5_ctab`) were removed. Comparison tests that require a vanilla `server.jar` (`ISRV_VANILLA_JAR`) or a saved world remain as `#[ignore]`.

## Data

The tables in `data/` (recipes, block sound names, collision boxes, physics, pistons, etc. — **factual data tables extracted from vanilla 1.8.9**) and some tables in `server/isrv-worldgen` (`blocks_table.rs`) and `server/isrv/src/dig_table.rs` were **extracted from vanilla 1.8.9/1.12.2** (dump tools are in the original repository). The 1.12.2 and 1.16.5 tables (block states, items, commands, sounds, particles, world generation settings, etc.) are extracted data in the same way. Structure templates (`data/minecraft/structures/*.nbt`) are not included; in 1.16.5 mode they are read at runtime from a vanilla 1.16.5 jar (environment variable `MC189RS_JAR_1165`, `./vanilla-1.16.5/server.jar`, etc.). The Mojang language file `en_US.lang` is not included in the repository. Statistics display names are read at runtime from `ISRV_LANG_FILE` or `./vanilla/en_US.lang` if present; otherwise the keys are used as-is.

## License

- Server: [GNU AGPL-3.0](LICENSE) with a [mod exception](LICENSE-EXCEPTION.md). If you distribute a modified server **or run it for others over a network**, you must publish its full source under the same license.
- Mod exception: mods and plugins that talk to Umbra only through the Veil ABI or the server plugin interface are not derived works of Umbra. Their authors may choose any license, including proprietary ones.
- `mods-sdk/` and `mods-examples/`: [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
- The vanilla-extracted tables in `data/` are not covered by any license from A2SIDE LLC.
- The Umbra name and logo (`assets/`) are all rights reserved by A2SIDE LLC. Forks must use their own name and logo.
- See [NOTICE.md](NOTICE.md) for details.

---

<p align="center">
  <sub>Developed by</sub><br>
  <a href="https://a2side.com"><img src="assets/a2side.png" alt="A2SIDE" width="200"></a>
</p>
