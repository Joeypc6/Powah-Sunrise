# Powah for Sunrise (Early Access)

<img src="icon.png" alt="Powah icon" width="96">

![Powah's blocks in the creative inventory](docs/images/capture-1.png)
![The guide's Reactor page](docs/images/capture-2.png)

Parity with the Java mod: see [PARITY.md](PARITY.md) (16 of 43 features confirmed the same in game; most others are
ported but not yet tested). Project page: https://joeypc6.github.io/Powah-Sunrise/

> **Early Access.** Everything below is ported; PARITY.md shows which parts are confirmed in game. Known gaps, each
> waiting on a Sunrise API: batteries can't go in curio slots and the Player Transmitter can't charge them (Curios, sunrise#1033); the charged
> snowball's lightning credits nobody (sunrise#6261). Performance: on a 167-block test base (8 creative cells, 128
> cables, 16 cells, 16 generators) Powah costs about 0.63 ms per server tick while idle and 1.37 ms while energy moves.
> Most of that was in the engine's energy transfer calls (sunrise#7308), which Sunrise has since made cheaper; not measured
> again on this build yet.

Powah 2.3.16 (owmii, LGPL-3.0) with the parts of Lollipop 3.2.9 (owmii, LGPL-3.0) it is built on, as a native
[Sunrise](https://playsunrise.net) mod (Minecraft Java 26.3): Hooks and Parts only, no mixins and no `[[inject]]`. Its logic was
checked against the Powah 2.3.16 jar and Lollipop's source. Textures, models
and language files are Powah's and Lollipop's. Licence: LGPL-3.0 (`LICENSE`, `COPYING.GPL-3.0`, `NOTICE`).

Pinned to Sunrise Dev 2026-12-02, commit `814d486a73389a36d02a4e5b1e04e43edd13a439` (`sunrise-mod.toml`). Optional
dependencies: GuideME (`^0.1`, the W guide and the `/powah` commands menu) and built-in JEI (`^26.3`, Powah's recipe
categories).

## Layout

- `sunrise-mod.toml`, `Cargo.toml`, `src/`: the mod.
  - `lib.rs`: the hooks, the block, block entity, item and menu Parts, the capability registrations;
  - `common.rs`: tiers, kinds, the config files (`config/powah/energy/*.toml`, `general_common.toml`), side config;
  - `energy.rs`: ENERGY, ITEM_ENERGY, FLUIDS and ITEMS for Powah's blocks and items, and the cables;
  - `machines.rs`, `ender.rs`, `reactor.rs`, `orb.rs`: the machines, the ender network, the reactor, energizing;
  - `items.rs`: binding cards, wrench, batteries, the photoelectric pane;
  - `screen.rs`: the screens and their buttons; `render.rs`: the block entity renderers and the orb's glow;
  - `viewer.rs`: the built-in JEI plugin for energizing recipes and categories driven by the server's `powah:config` payload;
  - `commands_menu.rs`: `/powah` (Powah has no commands; it opens the commands menu saying so).
- `assets/`, `data/`: generated from the Powah jar (and Lollipop's source zip) by `tools/make_fork_content.py`. It
  also writes the W guide (`assets/powah/ae2guide/`) and the legacy JEI data (`assets/powah/jei/`). Loot tables use
  26.3 keys (converted once; regenerating from the jar needs that conversion again).

## Build and test

`cargo sunrise-mod check` (also with `--with` for a GuideME checkout), `cargo clippy`, then `cargo sunrise-mod
build` for the `.smod` in `target/sunrise-mod/`. Releases are built by the tag workflow (`.github/workflows`).

## How it maps onto Sunrise

- **Energy is the game's ENERGY capability.** Each machine's buffer is the game's (`block_energy`, NeoForge's
  `SimpleEnergyHandler`); Lollipop's side config is a provider asked before the game's. Every move (giving by the
  sides, charging and draining items, the hopper, the player transmitter, a charging battery) is `move_energy`
  between two capabilities in a transaction, so other Sunrise energy mods' blocks and items work with Powah's.
- **Cables hold no energy, as in Java** (CableTile's capacity is 0): a cable's ENERGY handler hands what it is given
  along its network to the machines by their sides, inside the caller's transaction. A cable saves only the sides
  that reach energy.
- **Each machine's moves run in its own tick**, right after it (Lollipop's postTick): the tick works on a copy of the
  block entity's fields, writes back what changed, then moves energy through the capabilities.
- **Item energy is ITEM_ENERGY.** A battery keeps its energy in `powah:energy`; an energy cell item in its
  `minecraft:block_entity_data`, so placing it puts the energy back. A broken machine's item takes its energy and
  side config from the block entity's data (`block_drops`).
- **Fluids are FLUIDS.** The magmator's, thermo generator's and reactor's tanks are the game's (`block_fluids`)
  with Powah's fluid rules in front; a bucket on them is `move_resources` between the hand's ITEM_FLUIDS and the tank.
- **Menus and screens** are each block's mod menu and a `MenuPart` screen; every button is checked and applied on
  the server. Gauges and the ender cell's half-size channel numbers draw through `GuiCanvas`.
- **Config** is Forge's: `config/powah/energy/*.toml` and `general_common.toml` in the game's `config/` folder, read
  once at startup (the block energy buffers are declared from it at registration) and written with the defaults when
  missing.
- **The energy hopper** faces the nearest looking direction with an inventory (`state_for_placement`, both sides),
  and isn't placed without one, as `EnergyHopperBlock.isValidPosition`.
- **Worldgen** is Java's: the uraninite ores and dry ice as configured and placed features, added by biome modifiers
  declared at registration from `general_common.toml` (one placed feature per chance, so the config's chances apply).
- **The charged snowball** is a content thrown type copying the snowball; its hit strikes lightning
  (`projectile_impact`) and deals 3 to blazes.
- **The Powah book** opens the W guide, Java's manual.
- **The ender network** is saved with the world as Java's WorldSavedData is: on the overworld, as the level
  attachment `powah:network` in Java's layout. Every dimension's ender blocks share it in memory; it is written to the
  overworld at the end of each tick it changed in. Older worlds' `data/powah_network.txt` is read once and renamed.
- **Block use** answers `SUCCESS` on the client, as Lollipop's `onBlockActivated`; the server decides. A cable arm
  that reaches no energy answers `FAIL`.

## Differences from the Java mod

- **Player-held items are charged at the player's tick** (`player_tick_post`): the transmitter sets energy aside from
  its own buffer in its tick (at most four ticks' worth, given back when its card or player goes), and the player's
  tick gives it to their items, in whatever dimension they are (the dimensional card).
- **An inventory holding energy** is skipped for the hopper's facing one step later than in Java (at `entity_place`,
  which can ask the ENERGY capability); the block then turns at its first tick.
- **Curios**: Java's `curios:curio` item tag on the batteries can't ship: a Sunrise package may add files only in its
  own namespaces and to vanilla and convention tags (`tools/sunrise_extras.py` `curio_tag` keeps it for later). Java's
  Player Transmitter also charges items in curio slots (Lollipop's `CuriosCompat.getAllStacks`); that waits for a
  Curios API on Sunrise (sunrise#1033), so it charges the inventory and armour only.
- **Text the server sends** (the wrench's mode, the binding and link lines) is translatable text: the server has no
  language files.

## Checked against Powah 2.3.16

- No "+" into Powah's machines in JEI and no config screen, as in Java (neither exists in 2.3.16).
- The orb's glow: the real `energy_charge` texture on OrbModel's box, drawn additively as Lollipop's
  `entityBlendedNoDept` (`render.rs`, GLSL `shaders/core/orb_glow.vsh` and `.fsh`; the pipeline is optional, so a refused shader only loses the glow).

## Licence

LGPL-3.0, as Powah and Lollipop. See `LICENSE`, `COPYING.GPL-3.0` and `NOTICE`.
