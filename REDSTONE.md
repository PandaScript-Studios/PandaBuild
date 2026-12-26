# Farms and redstone

You design the farm. PandaBuild has no ready-made ones: it runs yours on a private, real Minecraft server and tells you what happened. Read the building guide too for the script basics and for making the farm look good, and the farm mechanics guide (`guide` with topic `farms`) for how each kind of farm works and how to calculate its output.

## How to work

1. **Ask what matters.** Game version, survival-friendly or not, rough size, AFK or not, and any server settings that differ from normal: hopper speed, mob caps, simulation distance, game rules. If the user has the server's folder on this computer, use `config_from`.
2. **Write down the mechanic** in one or two sentences: what makes the item, what triggers collection, how items travel and where they end up. If you can't, the build won't work either.
3. **Calculate the output** before building. `facts` has the game's exact drops, spawn odds and recipes, and the farm mechanics guide has the growth and spawning formulas.
4. **Build one module** (one slice, one cell), mark its output, and `test` it. Fix it until it works for hours without losing items.
5. **Repeat the module** with `part`, connect storage, and test the whole farm.
6. **Compare** the measured rate with your calculation, and with what the hoppers can carry. Explain any large gap.
7. **Decorate last**, then test again. Decoration often blocks light, spawning space or redstone.

Say whether a rate you give was measured or calculated, and for which version and settings.

## Script functions for farms

| Function | What it does |
|---|---|
| `contents(x, y, z, {"bone_meal 64", "bucket"})` | Fills a container, one slot after another. `""` leaves a slot empty, such as a furnace's input |
| `data(x, y, z, {…})` | Sets other block data, such as a sign's text |
| `entity(id, x, y, z, {…})` | Adds an entity, such as `entity("villager", 2, 1, 3)` |
| `output(x, y, z, label)` | Marks a container to count. Give both halves of a double chest the same label |
| `watch(x, y, z, label)` | Records a block's state changes tick by tick at the start of a test |
| `player(x, y, z)` | Where the AFK player floats. Default: just above the build |
| `schematic("farm.schem")` | Loads a WorldEdit schematic from the script's folder as a part, contents included. Its lowest corner is `0, 0, 0` |
| `at(tick, command)` | Runs a command during a test. `~` is relative to the script's `0, 0, 0` |

| `every(ticks, command)` | Repeats a command during a test, first after that many ticks |
| `biome("nether_wastes", "fortress")` | Where the test runs. The biome sets the dimension. The optional structure replaces its spawns with the structure's, everywhere |

Redstone dust connects by itself. Set the other directions yourself: `hopper[facing=west]`, `observer[facing=south]` (`facing` is the side that watches; power leaves the opposite side), `repeater[facing=south,delay=2]` (the signal leaves on the side opposite `facing`), `piston[facing=up]`.

`output`, `watch`, `contents`, `data` and `entity` work inside a `part` and turn with it. `at`, `every`, `player` and `biome` only affect tests. `contents`, `data` and `entity` are exported too.

### Starting from an existing farm

If the user has a farm they like as a `.schem`, study it before designing your own. Load it with `schematic`, find its switch and exits by reading blocks with `get`, and test it with the user's settings:

```lua
schematic("farm.schem"):paste(0, 0, 0)
output(4, 1, 9, "storage")
at(40, "setblock ~23 ~1 ~18 lever[face=floor,facing=north,powered=true]")
```

Then work out why it is built that way and design for the user's needs. Don't pass off someone else's farm as new, and ask before publishing one.

If it ends in an open water stream, add a collector to measure it. A stream can carry far more than one hopper, so give it enough hoppers that the farm is the limit, not the collector. Water added next to it doesn't start flowing by itself: set each block's `level`, such as `water[level=1]`.

## Testing

`test` pastes the last build into an empty world, adds a player so crops grow and mobs spawn, and fast-forwards the game. It reports:

- **Items per hour** for each output, over the whole run and over the second half. If the second half is much lower, something is filling up or getting stuck.
- **Clogged containers** and items still inside hoppers.
- **Items on the ground**, and where. Those under a minute old may still be on their way. Older ones are stuck. Items vanish after 5 minutes, so a steady loss shows up only as the last few minutes' worth.
- **Blocks that changed** soon after pasting. Observers fire once when pasted, so machines run one cycle at the start. Look for things that broke: torches with no support, washed-away dust, cane without water.
- **Entities alive at the end** and where they stand. In a mob farm, one type filling the cap means it can't leave. In any other farm, the positions show which dark spots need light.
- **Items used up** per hour from the containers' starting contents, such as bone meal or fuel. This is the net change: a farm that refills its own fuel shows less.
- **Experience** per hour that reached the player, and what was left lying around.
- **Watched blocks**, tick by tick, and the reply to every `at` command. "Another block" means that a different block is there, such as a piston head. To see what an `every` command does, run it once with `at` as well. The server shortens long replies.

Outputs are emptied about 20 times during a run, so a small chest is enough for a test. The storage the player needs is a separate question.

Run at least 60 minutes for mobs and 180 for crops: growth and spawning are random, and short runs vary a lot. A test stops after two minutes of real time and reports what it reached.

To check timing, place an input with `at` and `watch` the result:

```lua
at(20, "setblock ~4 ~1 ~0 redstone_block")
at(24, "setblock ~4 ~1 ~0 air")
watch(9, 1, 0, "output lamp")
```

### Doing what a player does

The player floats in creative mode and does nothing by itself. Use `every` for its actions:

```lua
-- Hit everything in the kill chamber once a second with a Looting III sword.
-- This counts as the player's kill, so rare drops and experience work.
at(0, "item replace entity @p weapon with netherite_sword[enchantments={looting:3}]")
every(20, "execute positioned ~ ~-60 ~ as @e[type=wither_skeleton,distance=..4] run damage @s 8 minecraft:player_attack by @p")
-- Hand a piglin its next gold ingot
every(120, "summon item ~2.5 ~1 ~2.5 {Item:{id:'minecraft:gold_ingot',count:1}}")
```

Use a real weapon's damage and speed, and keep to what a player could reach. Tell the user what the player has to do. To hit mobs whose damage cooldown matters, don't repeat faster than every 10 ticks.

### Matching the user's server

Pass `settings` as a list. A name the server doesn't know is an error that lists the valid ones.

| Setting | Normal value | Effect |
|---|---|---|
| `spigot:world-settings.default.ticks-per.hopper-transfer=8` | 8 | Ticks between hopper moves |
| `spigot:world-settings.default.ticks-per.hopper-check=1` | 1 | How often an idle hopper looks for items |
| `spigot:world-settings.default.hopper-amount=1` | 1 | Items per move |
| `spigot:world-settings.default.mob-spawn-range=8` | 8 | Chunks around a player where mobs spawn |
| `bukkit:spawn-limits.monsters=70` | 70 | Hostile mob cap |
| `paper:hopper.cooldown-when-full=true` | true | Full hoppers check less often |
| `server:simulation-distance=10` | 10 | Chunks around a player that run |
| `gamerule:randomTickSpeed=3` | 3 | Growth speed. Named `random_tick_speed` since 1.21.11 |

Any other key in `spigot.yml`, `bukkit.yml` or Paper's world defaults works the same way. `config_from` copies those files and the gameplay part of `server.properties` from an existing server. Plugins aren't copied, so changes made by a plugin have to be passed as settings, if a setting for them exists.

### What a test can't tell you

- The world is empty, so every mob spawns in the farm. In survival, caves within 128 blocks take part of the mob cap until they are lit up.
- The world is flat and empty and has one biome. There are no slime chunks to rely on, no real structures and no portals to another dimension. Raids and trades can't be measured.
- The nether has its bedrock roof at y 127, so build below it. A farm on top of the roof can't be tested.
- A structure's spawns apply everywhere in the test, not only inside its real bounds. Keep the farm inside them yourself.
- Nothing is lagging. On a busy server, everything runs slower.

## Numbers worth knowing

These are for normal settings. Test anything that matters.

- A hopper moves 2.5 items per second, 9,000 per hour. One hopper line is the limit for everything that flows through it; add lines or use water.
- Redstone components work in steps of 2 game ticks. An observer pulses for 2 ticks, 2 ticks after the change it saw.
- Dust carries a signal 15 blocks. A repeater restores it.
- Water flows 7 blocks from its source, and a source every 8 blocks keeps items moving. Over other source water it spreads only 1 block. A removed source comes back only between two others.
- Hostile mobs need light level 0, a solid full block below and two free blocks. They spawn 24 to 128 blocks from the player, and stand still when more than 32 away.
- A fall of 23 blocks or more kills most ordinary mobs. Endermen and witches need more.
- Hoppers collect items through mud and soul sand, because those blocks are slightly lower than a full block.

## Designing a farm worth using

- **Lossless first.** Enclose crops in glass so nothing pops out of reach. Water behind glass, never open next to the collection.
- **Trigger only on work.** Observers that fire when something has grown are quieter than a clock and cause less lag. One observer can serve a row if the harvest leaves the other plants alone.
- **Keep updates few.** Long hopper lines, always-running clocks and hundreds of loose items make server owners ban farms. Collect with water where possible, and give the farm an off switch.
- **Keep unwanted mobs out.** Spiders are wider than a one-block gap: a carpet in every 3x3 of floor stops them. Light or slab every other surface, inside the farm too: mobs fit between crops, and Endermen carry away dirt, mud and sand.
- **Tileable modules.** Design the slice so copies share walls and don't trigger each other.
- **Access.** Leave a way to reach the chests, the redstone and any part that needs refilling.

`examples/farms` in the repository has two tested designs, a stacked sugar cane farm and a hostile mob tower.
