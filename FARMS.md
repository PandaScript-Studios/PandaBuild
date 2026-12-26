# Farm mechanics and output

What makes each kind of farm work, and how to calculate what it will produce before you build it. Use it to design farms of your own. The redstone guide covers script functions and testing.

## Working out a rate

1. **Look up the drop.** `facts` gives the exact average drop, spawn odds and recipes from the game's own files. Don't use remembered numbers for these.
2. **Find the event** that makes the item: a growth step, a kill, a cycle of a machine.
3. **Calculate**: `items per hour = events per hour × average drop × share collected`.
4. **Find the limit.** Compare the result with every stage after it: hoppers, furnaces, crafters, storage. The slowest stage is the real rate.
5. **Calculate the inputs** too: bone meal, fuel, gold, food.
6. **Test**, then compare. Within about 15% is a good match for a long run. A bigger gap means the farm has a fault or your model misses something. Find out which.

One hour is 72,000 game ticks. A script can do the arithmetic and `print` it.

**Work backwards from a target.** To reach 1,000 sugar cane per hour at 3.3 per plant, you need about 305 plants before losses, so plan 340.

## Growth by random ticks

At the normal `randomTickSpeed` of 3, a block gets a random tick every 1,365 game ticks on average, or 52.7 per hour. That scales directly with the setting. Only chunks within simulation distance of a player are ticked.

`events per hour = 52.7 × chance ÷ steps needed`

| Plant | Chance per random tick | Steps | Per plant per hour |
|---|---|---|---|
| Sugar cane, cactus | 1 | 16 per block | 3.3 blocks |
| Bamboo (light 9) | 1/3 | 1 per block | 17.6 blocks |
| Kelp | 14% | 1 per block | 7.4 blocks |
| Cave, weeping and twisting vines | 10% | 1 per block | 5.3 blocks |
| Nether wart | 10% | 3 | 1.8 harvests |
| Cocoa | 20% | 2 | 5.3 harvests |
| Sweet berries | 20% | 2 after a harvest, 3 when new | 5.3 harvests |
| Wheat, carrots, potatoes | see below | 7 | up to 2.5 harvests |
| Beetroot | two thirds of the crop chance | 3 | up to 3.9 harvests |
| Melon, pumpkin (stem grown) | crop chance × share of its 4 sides that are free soil | 1 | up to 17.6 |
| Saplings (light 9, room to grow) | 1/7 | 2 | 3.8 trees |
| Budding amethyst | 20%, picks one of 6 sides | 4 per cluster | 0.44 clusters per open side |
| Lava dripping into a cauldron | 15/256 | 1 | 3.1 buckets |
| Water dripping into a cauldron | 45/256 | 1 per level | 9.3 levels |

These are averages for plants harvested as soon as they are ready. Harvesting less often loses growth, because a full plant stops.

**Crop chance** depends on the soil. Start with 1, add 3 if the farmland under the plant is wet (1 if dry), and add 0.75 for each of the 8 neighbours that is wet farmland (0.25 if dry). Halve the total if the same crop stands on a diagonal, or on both a row and a column side. The chance is `1 / (floor(25 / total) + 1)`. So wet rows with another crop between them get 1/3, and a full field of one crop gets 1/6. Crops need light 9.

**Bone meal** makes growth depend on dispensers instead of time. It does nothing for sugar cane, cactus or nether wart in Java Edition. A composter gives 1 bone meal per 7 filled layers, and the first item always counts, so one costs `1 + 6 / chance` items: about 21 at 30% (seeds, kelp, saplings), 13 at 50% (cane, melon slices), 10 at 65% (wheat, carrots), 8 at 85% and 7 at 100%. Check that a farm which feeds itself makes more than it uses.

**Kelp and the vines** stop growing at age 25, which the top block keeps count of. Cutting restarts the count at a random age, so now and then a plant stops early. Don't wait on a single plant: let any plant in a group trigger the harvest for all, or cut on a timer.

## Mob farms

**Spawn rate**, if mobs are removed as soon as they appear and the floor is dark:

`mobs per hour = floor blocks × 281 ÷ (blocks from the world's bottom to the highest block in the column + 1) × mobs per attempt`

The bottom is y -64 in the overworld and 0 in the nether, where the bedrock roof makes the divisor about 129 at any height. Mobs per attempt measured 3.6 in a plains biome and 9.4 with a fortress's spawns, because its groups are bigger. Multiply by the mob's share from `facts`. A real farm gets less, because mobs take time to leave: take this as the ceiling, and expect the time mobs spend walking to decide the rest.

**Cap.** Paper counts mobs per player: up to 70 monsters around each one at normal settings. When the cap is full, nothing spawns. Output therefore depends mostly on how fast mobs die, so move them out within seconds. A bigger floor can do worse than a small one if mobs walk further to leave it.

**Place.** Mobs spawn 24 to 128 blocks from the player, vanish at once beyond 128, and vanish slowly beyond 32. Servers often shrink the range with `mob-spawn-range`. Put the AFK spot where the farm is the only spawnable area in range.

**Height.** Each attempt picks a random height between the bottom of the world and the highest block in that column. The lower the farm and the less above it, the more attempts hit. Try `height` in a test.

**Surface.** Monsters need a full block, light level 0 (up to 7 or 11 for some nether mobs), and room for their size: wither skeletons need 3 full blocks, most others 2. With half a block less they may spawn and then get stuck. They don't spawn on glass, leaves, bottom slabs, carpet or rails. Groups spread several blocks sideways on the same level, so wide floors beat narrow ones.

**Which mobs.** `facts` lists each biome's and structure's odds. To favour one mob, block the others: ceilings 2 blocks high stop endermen and wither skeletons, carpet in every 3x3 stops spiders, and trapdoors under the ceiling leave room only for creepers.

**Moving them.** Water pushes most mobs, but not endermen, and doesn't work in the nether. Mobs walk off edges if an open trapdoor there makes them think it's floor. Bait also works: iron golems and villagers for zombies, an endermite in a minecart for endermen, turtle eggs for zombies, and cats scare creepers. Mobs hit back, so protect the bait: skeletons, blazes and wither skeletons can kill an iron golem in minutes.

**Killing them.** A fall does `blocks − 3` damage. Check health first:

| Health | Mobs | Fall that kills |
|---|---|---|
| 16 | Spider | 19 |
| 20 | Zombie, skeleton, creeper, wither skeleton, zombified piglin | 23 |
| 24 | Pillager | 27 |
| 26 | Witch | 29 |
| 40 | Enderman | 43 |

One block less leaves them on one health point, for a player to finish. Slimes above the smallest size split when killed. Blazes, chickens, iron golems and magma cubes take no fall damage. Magma blocks, campfires, lava, drowning and suffocation work without a player.

**Player kills** decide two things: experience and rare drops. `facts` marks drops that need a player's kill. Looting works from the weapon the player holds. In survival a player reaches 3 blocks, a netherite sword does 8 damage and a diamond sword 7, and a full swing takes 13 ticks.

`items per hour = kills per hour × drop`. Kills per hour is the number to test, because it depends on the shape of the farm.

| Farm | What it needs |
|---|---|
| Spawner | Player within 16 blocks. 4 tries every 200 to 799 ticks, so at most about 580 mobs per hour. Stops while 6 of its mobs are within its 9x9 area, so move them out |
| Fortress | Wither skeletons and blazes spawn only inside the fortress's bounds. Skulls need a player's kill |
| Enderman | The end's outer void, 24 or more blocks from the island, so the farm is the only floor in range |
| Gold | Zombified piglins from nether wastes, or from portal blocks in the overworld. Angering one angers the group |
| Guardian | Water inside the ocean monument's bounds |
| Witch | Inside the swamp hut's bounds, or in the general mix |
| Slime | Swamps at night between y 51 and 69, or slime chunks below y 40 at any light. Slime chunks depend on the world's seed |
| Hoglin | Crimson forest floors. They avoid warped fungus and portals |
| Iron golem | 3 villagers who slept within the last day and are frightened by a zombie they can see. Glass blocks their view, so leave a gap at eye height, and break the view now and then or they never sleep. Keep the zombie under a solid roof, or it burns. A golem appears up to 8 blocks away sideways and 6 up or down, if none is within 16 blocks. One group of three gave about one golem a minute in a test |
| Raid | A village, and a player with bad omen |

## Animals and villagers

- **Chickens** lay an egg every 6,000 to 12,000 ticks, 8 per hour each.
- **Breeding** has a 5 minute cooldown, and young take 20 minutes to grow. Two adults give at most 12 young per hour.
- **Sheep** regrow wool by eating grass, so keep grass under them and next to it. Dispensers with shears work.
- **Bees** fill a hive after 5 trips, for 3 honeycomb with shears or 1 bottle. A campfire below keeps them calm when a player harvests.
- **Villagers** farm crops and throw food to others who lack it. Fill a farmer's inventory with seeds so it can't keep the harvest. They restock trades up to twice a day at their workstation.
- **Piglins** take one gold ingot at a time and look at it for about 6 seconds, so 600 per hour each. `facts piglin_bartering` gives the average return per ingot. Adults only, and they turn into zombies in the overworld.
- **More than 24 mobs in one block** damage each other (`maxEntityCramming`).

## Machines

| Stage | Speed at normal settings |
|---|---|
| Hopper | 9,000 items per hour |
| Dropper, dispenser | One item per pulse, no faster than every 4 ticks |
| Furnace | 360 items per hour. Blast furnace and smoker 720 |
| Crafter | One craft per pulse. Fed by hoppers, it is limited by 9,000 ÷ items per craft |
| Water stream | Far more than hoppers can pick up at its end |

**Fuel**, in items smelted: lava bucket 100, coal block 80, dried kelp block 20, blaze rod 12, coal or charcoal 8, wood 1.5, bamboo 0.25. Share items evenly over furnaces: `furnaces = items per hour ÷ 360`, rounded up.

A lit furnace keeps burning its fuel when it has nothing to smelt, so these numbers only hold for a steady supply. If items trickle in, collect them into batches first, or most of the fuel is wasted.

**Item sorter.** A hopper under the stream, pointing into a comparator's hopper, holds 41 of the item plus 4 named fillers. With 45 items in it the comparator gives a signal of 2, and with 46 a signal of 3. Lay the dust so that only 3 reaches the torch that locks the hopper below: it then passes on every item above 45. Unlike neighbours must not share power. Test with a stream that holds other items too.

**Crafter.** It crafts on the rising edge of a pulse, and its `orientation` sets where the result goes: `orientation=down_south` faces down. It pushes the result into a container in front, and drops it on the ground when that is full, so stop the pulses or add an overflow.

**Overflow.** Something always fills up. End every sorter with an overflow chest or a lava block, and stop the farm when storage is full.

**Redstone parts for collecting:** observers see growth, comparators read containers, cauldrons, composters and hives, and pistons break cane, bamboo, melons, pumpkins, kelp and cactus. Pistons lose no crops but do replant nothing. Water breaks wheat, carrots, warts and most small plants. Pistons can push drops into gaps where water doesn't reach, so check for stuck items.

**Blocks.** Lava over water flow makes cobblestone, lava next to blue ice over soul soil makes basalt, and a lava source touched by water makes obsidian. Something still has to break them: a player, TNT, or a wither.

## Inventing a farm

Start with the question "what does the game do by itself that ends in this item?" and list every answer: a growth step, a drop, a trade, a recipe, a block that breaks. `facts` shows all recipes and drops for an item. Then:

1. Estimate each route's rate per block of space, and its inputs.
2. Pick the one that fits the player's stage, space and rules.
3. Look for what goes to waste. Can a by-product feed the farm, as bone meal, fuel or bait?
4. Decide what detects "ready", what harvests, and what happens when storage is full.
5. Build the smallest module that shows the mechanic working, and test it before anything else. If the mechanic itself is uncertain, test it alone, with no redstone.
6. Multiply it up, then test the whole.

If a rate looks too good, check it: a test that counts its own starting items, or a player standing in creative, can fool you.
