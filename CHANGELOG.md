# Changelog

## 2.3.17-alpha.1

- Built for Sunrise Dev 2026-12-02 (`814d486`).
- The Energy Hopper skips an inventory that holds energy when it picks its facing, as in Java (sunrise#6260).

## 2.3.17 (Early Access, not released)

The first Sunrise release: Powah 2.3.16 (owmii) moved from the Horizon port to Sunrise's mod API, pinned to Sunrise
Dev 2026-11-26 (`ba1f24e`).

- Every block, item, screen and renderer of Powah 2.3.16, checked against the Java jar: generators (Furnator,
  Magmator, Thermo Generator, Solar Panel, Reactor), Energy Cells, cables, Ender Cells and Gates, the Energy Hopper,
  Discharger and Player Transmitter, energizing, the wrench, binding cards, batteries and the Lens of Ender.
- Cables hold no energy and pass it straight through, as in Java. Energy is the game's ENERGY capability, so other
  Sunrise energy mods work with Powah's blocks and items.
- World generation: uraninite ores (poor, normal and dense) in the overworld and dry ice in cold biomes, with
  `general_common.toml`'s chances and switches.
- The ender network is saved with the world (the overworld's world data, in Java's layout). Worlds saved by earlier
  test builds (`data/powah_network.txt`) carry their network over once.
- The charged snowball strikes lightning where it lands and hurts blazes.
- The Reactor shows where it will form (green or red mark) while you hold reactor blocks, and its screen has Java's
  gauge tooltips. Energy blocks' items show their stored energy, transfer rates and generation.
- The bound binding cards look bound; the Powah Book opens the W guide (with GuideME installed).
- The creative tab holds Java's 143 items (no stray model-only items), and every item opens a guide page with W.
- A Reactor short of blocks is refused on the client too, as in Java, so the hand never shows one item too few.
- Reactor items show their block in every slot, in the hand and in the guide, and a built Reactor no longer shows
  streaks where its parts drew under the shell.
- Faster: idle cables cost nothing per tick, a cable network works out its ends once, pushes that can't move any
  energy (every reachable cell full) are skipped, empty item slots aren't asked, and neighbours' capabilities are
  kept between ticks. Measured on a 167-block test base: 0.63 ms per server tick idle, 1.37 ms while energy moves
  (from 3.0 ms); most of what is left is in the game's energy calls (sunrise#7308).

Known gaps (Early Access): curio slots (sunrise#1033), the snowball lightning's thrower (sunrise#6261).
- The W guide in English, French, Brazilian Portuguese, Russian and Simplified and Traditional Chinese.

Not yet: the Player Transmitter can't charge items in curio slots (Sunrise has no Curios yet), and the charged
snowball's lightning doesn't credit its thrower.
