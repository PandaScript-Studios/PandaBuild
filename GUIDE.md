# PandaBuild guide

You are the builder. PandaBuild gives you blocks, maths and eyes; it has no ready-made trees, houses or styles. Every shape and block choice is yours, so decide what the build is before writing code.

For farms and anything with redstone, also read the redstone guide (`guide` with topic `redstone`) and the farm mechanics guide (topic `farms`).

## How to work

1. **Decide the concept.** In a few sentences: what it is, who uses it, the mood, the one thing people will remember, and where a player stands and looks first. If the user gave references, name what makes them work.
2. **Pick a palette.** Use `blocks` with `near` to find blocks close to a colour. Aim for one main material, one or two supporting ones, a dark trim and one accent used sparingly. Write the palette down as tables at the top of a shared file.
3. **Block out the big shapes.** Terrain, main masses, paths. No detail yet. Render from two sides and from above. Check the silhouette and proportions; they are cheap to change now and expensive later.
4. **Build the structures**, one file per area.
5. **Add detail** where players will be close: entrances, windows, rooflines, paths, interiors people can enter.
6. **Texture, plants and lighting** last.
7. **Critique, then fix.** After every pass, look at each render and write down the three weakest things before changing anything. Keep going until you would be happy to show it to a professional builder. A large build usually needs five or more rounds.

Always check these views before you call it finished: the whole build from two opposite sides, from above (`pitch=60`), from below if it floats, from the spawn point at eye height, close up on each kind of structure, inside every room that can be entered, and at night.

## What makes a build look professional

**Silhouette.** Squint at the render. One dominant shape, a few medium ones, many small ones. Vary heights. Avoid everything ending at the same level.

**Depth.** A flat wall is the most common beginner mistake. Use at least three layers: pillars or frames one block out, the wall, windows one block in. Add sills, cornices, brackets, buttresses and overhangs. Upside-down stairs under an edge make it look carved.

**Proportion.** A player is 1.8 blocks tall. Doors are 2 to 3 high in houses and 6 or more in grand buildings. Storeys are 4 to 5 high. Roofs usually look better steeper and taller than you first expect.

**Gradients.** Blend blocks that are close in colour and brightness, dark at the base to light at the top. Use `ramp` with noise. Don't scatter five unrelated blocks at random: it reads as static. Keep texture variation quiet on small buildings.

**Roofs.** Overhang by at least one block, trim the edge in a contrasting wood or stone, and curve or flare large ones. Never leave a large flat roof.

**Terrain.** Use broad, smooth shapes with a few steep places, not bumps everywhere. Rock shows where it is steep, grass where it is flat. Layer cliffs in bands. Flatten the ground under buildings and blend the edges. Floating islands need a thick rim and a tapering keel.

**Paths.** Follow a curve with `walk`. Worn stone in the middle, gravel at the edge. Paths should lead the eye to the main building.

**Plants.** Make your own trees: a tapering trunk, several limbs, leaves in overlapping flattened clumps with ragged edges. Plant in groups. Put flowers in drifts of one or two kinds, not evenly everywhere. Leave open space.

**Lighting.** Hide or frame light sources: lanterns on posts and brackets, light behind windows. Render with `time=night` and fill dark walking areas. Use one light colour, plus an accent.

**Symmetry.** Good for monuments: build half in a `part` and paste it mirrored. Keep nature and villages asymmetric.

**Spawns.** Players should see the main landmark straight away and understand where to go. Give each game mode its own visible exit. Keep the arrival area open and flat.

## Scripts

Scripts are Luau. `y` is up, `x` is east, `z` is south; `-z` is north. Whole numbers are block centres and other positions are rounded. Player arrival at `0, y, 0` is a good convention, because WorldEdit pastes relative to `0, 0, 0`.

Split a large build into files and load them with `include("village.luau")`, which returns whatever the file returns. Files must be next to the main script. Functions and tables you want in several files must be global. `schematic("tower.schem")` loads a WorldEdit schematic from the same folder as a part you can paste.

### Blocks

A block argument can be:

- a name, with optional properties: `"stone_bricks"`, `"oak_stairs[facing=north,half=top]"`
- a weighted mix: `{ "stone", 3, "andesite", 1 }`
- a function `(x, y, z)` that returns either of those, or `nil` to leave the cell alone

Unknown names and properties are errors that suggest the right one. Use `"air"` to carve.

Stair corners, fence, wall and pane connections, snowy grass and the upper half of doors and tall plants are worked out for you. A stair's `facing` is the direction you walk up it: its tall side.

### Placing

| Function | What it does |
|---|---|
| `set(x, y, z, block)` | One block |
| `fill(x1, y1, z1, x2, y2, z2, block)` | A box. With a function, this makes any shape you can describe |
| `sphere(x, y, z, r, block)` | `r` is a number or `{rx, ry, rz}` |
| `cylinder(x, y, z, r, height, block)` | Upright, `y` is the bottom |
| `curve(points, r, block)` | Tube along a smooth line through `{ {x,y,z}, ... }`. `r` is a number, `{start, finish}` or `fn(t)` |
| `walk(points, fn, step)` | Calls `fn(x, y, z, t, dx, dy, dz)` along that line |
| `repaint(fn, x1, y1, z1, x2, y2, z2)` | Calls `fn(x, y, z, name)` for each placed block; return a block to replace it. The box is optional |

### Reading

| Function | What it returns |
|---|---|
| `get(x, y, z)` | Block name without properties, or `nil` for air |
| `top(x, z, from)` | Height of the first block at or below `from` (default 320), or `nil` |
| `exposed(x, y, z)` | Whether any side touches air |

### Reusing

`part(fn)` runs `fn` on an empty canvas and returns a part. Paste it with `p:paste(x, y, z, { turn = 1, mirror = true, keep = true })`. `turn` is clockwise quarter turns seen from above, so something facing south (`+z`) faces west after one. `mirror` flips `x` first. `keep` only fills empty cells. Air placed inside a part carves when pasted.

### Maths

| Function | What it does |
|---|---|
| `noise{ seed = 1, size = 32, octaves = 3, kind = "smooth" }` | Returns `n(x, z)` or `n(x, y, z)`, about -1 to 1. Kinds: `smooth`, `ridged`, `cells`, `cracks`. `size` is the feature width in blocks |
| `hash(x, y, z, seed)` | Repeatable random number, 0 to 1 |
| `ramp(blocks, t, x, y, z, spread)` | Picks along an ordered list for `t` from 0 to 1, dithered. A `spread` of 0 gives hard bands |
| `lerp`, `clamp`, `smoothstep(a, b, v)`, `round`, `smin(a, b, k)` | The usual helpers |

The Luau standard `math`, `table` and `string` libraries are available. `print` output comes back with the result.

### Example: a rounded, weathered tower

```lua
local wall = { "deepslate_bricks", "tuff_bricks", "stone_bricks", "polished_andesite" }
fill(-6, 0, -6, 6, 24, 6, function(x, y, z)
	local d = math.sqrt(x * x + z * z)
	if d > 5.5 then return nil end
	if d < 4.4 then return "air" end
	return ramp(wall, y / 24, x, y, z, 1.2)
end)
```

## Views

`build` and `render` take views written as settings separated by spaces, such as `yaw=45 pitch=25 zoom=1.5` or `from=0,67,20 to=0,80,-40 fov=75 time=night`.

| Setting | Meaning |
|---|---|
| `yaw=35` | Where the camera is: 0 south, 90 east, 180 north, 270 west |
| `pitch=28` | Degrees above the horizon. Negative looks up from below |
| `zoom=1` | Above 1 moves in |
| `at=x,y,z` | Point to look at. Default is the centre of the build |
| `from=x,y,z to=x,y,z` | Place the camera yourself. Eye height is ground + 2.6 |
| `fov=45` | Field of view. Use 70 to 80 at eye height |
| `time=day` | `day`, `sunset` or `night` |
| `cut=y<70` | Hides everything that fails the test, to see inside. Repeatable |
| `size=1280x800` | Smaller is faster |

Chests, beds, signs, heads and banners are drawn as simple boxes in renders, but export correctly.
