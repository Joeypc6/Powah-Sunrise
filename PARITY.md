# Powah for Sunrise: parity audit

Audited 2026-12-05 against Powah 2.3.16 and the parts of Lollipop 3.2.9 it uses (owmii).

**Parity: 37% (16 of 43 rows Same).** "Same" needs evidence from a test or from play on a Sunrise build. A feature
whose code is ported but has no such evidence is marked Untested, not Same.

Evidence used:
- In-game tests on Sunrise main builds, 2026-11-28/29: furnator, solar panel, cables, energy cells, save/reload,
  reactor build and placement, guide, Jade, creative tab.
- A smoke run on Sunrise Dev ba1f24e: every Powah block placed, all 11 menus opened, the world reloaded.
- A new-world worldgen check.

| # | Feature | Status | Evidence / notes |
|---|---|---|---|
| 1 | Furnator (burns furnace fuel into FE) | Same | Burned coal into 10,000 FE; fuel and stock kept over save/reload |
| 2 | Magmator (hot fluids, bucket into tank) | Untested | Placed and menu opened only |
| 3 | Thermo Generator (heat source + coolant) | Untested | Placed and menu opened only |
| 4 | Solar Panel (daylight, open sky) | Same | Filled to 5,000 FE in daylight |
| 5 | Reactor: 36 blocks form one 3x4x3 structure | Same | Built from 10 in creative; formed shell drawn as in Java |
| 6 | Reactor: uraninite fuel, carbon, redstone, coolants, heat, generation | Untested | Code ported; not run in game |
| 7 | Reactor item: needs 36 outside creative, placement mark, refused on both sides | Same | The client and the server both keep the count; red/green mark seen |
| 8 | Energy Cells (6 tiers): store, accept, give by side | Same | A basic cell filled to its 1,000,000 FE through cables |
| 9 | Creative Energy Cell (always full) | Same | Refills to max every tick |
| 10 | Energy Cables: join, hold no energy, pass straight through at the tier's rate | Same | Cables hold 0; 1,400 FE/t through basic cables matches the config |
| 11 | Cable side screen (per-side config, redstone mode) | Untested | Screen opens from a connected arm; buttons not tested |
| 12 | Ender Cell (owner, 12 channels) | Untested | Placed and menu opened only |
| 13 | Ender Gate | Untested | Placed and menu opened only |
| 14 | Ender network saved with the world | Untested | Not checked across a restart |
| 15 | Energy Hopper: charges items in the inventory it faces | Untested | Not run with items |
| 16 | Energy Hopper: facing when placed next to a block holding energy | Engine-blocked | Turns one tick late; [sunrise#6260](https://github.com/sunrise-org/sunrise/issues/6260) |
| 17 | Energy Discharger | Untested | Placed and menu opened only |
| 18 | Player Transmitter: charges the bound player's inventory and armour | Untested | Not run with a bound card |
| 19 | Player Transmitter: charges curio slots | Engine-blocked | No Curios on Sunrise; [sunrise#1033](https://github.com/sunrise-org/sunrise/issues/1033) |
| 20 | Energizing Orb + Rods: recipes, linking, energy into the orb | Untested | Placed only |
| 21 | Energizing Orb glow and items, rods' beams | Untested | Not seen while working |
| 22 | Batteries: charge, item bar, tooltip | Untested | |
| 23 | Batteries in curio slots (`curios:curio` tag) | Engine-blocked | [sunrise#1033](https://github.com/sunrise-org/sunrise/issues/1033) |
| 24 | Binding Card / Dimensional Binding Card (bind, bound look) | Untested | |
| 25 | Wrench (link rods to orb, side config modes) | Untested | |
| 26 | Charged Snowball (lightning, blaze damage) | Engine-blocked | The lightning credits nobody; [sunrise#6261](https://github.com/sunrise-org/sunrise/issues/6261) |
| 27 | Aerial Pearl, Lens of Ender, Photoelectric Pane | Untested | |
| 28 | Materials, crystals, uraninite, dielectric parts (items present) | Same | All 143 items in the creative tab with their textures |
| 29 | Crafting recipes | Untested | Recipe files shipped; not crafted in game |
| 30 | Broken machines keep energy and side config in the item | Untested | |
| 31 | Save/reload keeps every machine's data | Same | Energy, fuel, stock and cable sides identical after reload |
| 32 | Worldgen: uraninite ores (poor, normal, dense) | Same | New-world check: ores generate, no errors |
| 33 | Worldgen: dry ice in cold biomes | Untested | |
| 34 | Energy config files (`config/powah/energy/*.toml`) | Same | Written with defaults; rates read from them in game |
| 35 | `general_common.toml` switches (ore gen, lens of ender, pearls, cards) | Untested | |
| 36 | Powah Book opens the manual | Same | Opens the GuideME guide |
| 37 | Guide pages (31 pages, 6 languages) | Same | Pages and navigation draw; every item opens a page |
| 38 | JEI: energizing, magmatic fluids, coolants, solid coolants, heat sources | Untested | JEI loads with Powah; the categories weren't opened |
| 39 | Energy tooltips and Jade (stored / capacity) | Same | Jade shows "0FE / 1MFE" on a cell |
| 40 | Creative tab (Java's 143 items) | Same | Seen in game |
| 41 | Reactor screen gauges and tooltips | Untested | Screen opens; tooltips not checked |
| 42 | Machine screens open (all 11 menus) | Same | All 11 opened in the smoke run |
| 43 | `/powah` commands menu | Untested | |

## Known issues (rows not Same and not Untested)

- Energy Hopper next to a block that holds energy turns away one tick late (sunrise#6260).
- No curio slots: batteries can't go there, and the Player Transmitter doesn't charge them (sunrise#1033).
- The charged snowball's lightning credits nobody (sunrise#6261).
