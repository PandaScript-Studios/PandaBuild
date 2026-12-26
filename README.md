<div align="center">

<img src="docs/hero.webp" alt="A floating island spawn at sunset, with a cathedral, timber village, cherry trees and three portal islands" width="100%">

# PandaBuild

**Ask your AI agent for a Minecraft build. Get a finished `.schem` or `.litematic`.**

[![CI](https://github.com/PandaScript-Studios/PandaBuild/actions/workflows/ci.yml/badge.svg)](https://github.com/PandaScript-Studios/PandaBuild/actions/workflows/ci.yml)
[![MIT licence](https://img.shields.io/badge/licence-MIT-2ea44f)](LICENSE)
[![Made with Rust](https://img.shields.io/badge/made_with-Rust-b7410e)](Cargo.toml)
[![Works over MCP](https://img.shields.io/badge/works_over-MCP-6f42c1)](https://modelcontextprotocol.io)

[Quick start](#quick-start) · [How it works](#how-it-works) · [Gallery](#gallery) · [Farms](#farms-and-redstone) · [Paste it in game](#paste-it-in-game) · [Building guide](GUIDE.md)

</div>

> *"Make me a spawn for my server."*

The agent plans the build, writes it as a script, looks at renders of the result and fixes what looks weak. PandaBuild gives it the blocks, the renderer and the exporter.

**There are no preset buildings, trees or styles.** Every shape and block in these pictures was chosen by an AI agent.

<div align="center">
<img src="docs/turntable.webp" alt="The spawn island rotating through a full turn" width="80%">
</div>

## Quick start

**1. Install.** You need [Rust](https://rustup.rs) 1.89 or newer, a C++ compiler, and Minecraft Java Edition launched at least once.

```bash
cargo install --git https://github.com/PandaScript-Studios/PandaBuild
```

**2. Connect your agent.** For Claude Code:

```bash
claude mcp add --scope user pandabuild -- pandabuild mcp
```

<details>
<summary>Other MCP clients</summary>

```json
{
  "mcpServers": {
    "pandabuild": { "command": "pandabuild", "args": ["mcp"] }
  }
}
```

If the client can't find `pandabuild`, use the full path: `~/.cargo/bin/pandabuild` with `~` written out.

</details>

**3. Ask for something.**

```text
Use PandaBuild to make me a spawn for my server. Medieval harbour theme, 4 portals.
Show me renders as you go and keep improving it until it looks professional.
```

> [!IMPORTANT]
> PandaBuild uses the newest Minecraft version it finds in the official launcher, Prism or Modrinth. If your server is older, set `PANDABUILD_JAR` to that version's client `.jar` so the build only uses blocks your server has.

## How it works

```mermaid
flowchart LR
    A[You ask] --> B[Agent writes<br/>a build script]
    B --> C[PandaBuild<br/>runs it]
    C --> D[Agent looks<br/>at the renders]
    D -- fixes what looks weak --> B
    D -- happy with it --> E[.schem / .litematic]
```

The example spawn is split into parts, and each script adds a layer:

<table>
<tr>
<td width="50%" align="center"><img src="docs/stage-1.webp" alt="A bare floating island"><br><b>1. Terrain</b></td>
<td width="50%" align="center"><img src="docs/stage-2.webp" alt="The island with a cathedral, plaza and paths"><br><b>2. Landmark and paths</b></td>
</tr>
<tr>
<td width="50%" align="center"><img src="docs/stage-3.webp" alt="Houses, bridges and portal islands added"><br><b>3. Village and portals</b></td>
<td width="50%" align="center"><img src="docs/stage-4.webp" alt="The finished island with trees and vines"><br><b>4. Trees, water and plants</b></td>
</tr>
</table>

Builds are written in [Luau](https://luau.org), a small, fast scripting language. This is a whole tower:

<img align="right" src="docs/tower.webp" alt="The round stone tower with a green roof that this script builds" width="230">

```lua
local wall = { "deepslate_bricks", "tuff_bricks",
               "stone_bricks", "polished_andesite" }
local roof = { "dark_prismarine", "warped_planks",
               "oxidized_cut_copper" }

fill(-9, 0, -9, 9, 44, 9, function(x, y, z)
  local d = math.sqrt(x * x + z * z)
  if y > 26 then
    local t = (y - 26) / 18
    if d > 8.6 * (1 - t) ^ 1.25 then return nil end
    return ramp(roof, t, x, y, z, 0.8)
  end
  local flare = 2 * smoothstep(6, 0, y)
              + 1.6 * smoothstep(21, 25, y)
  if d > 5.5 + flare then return nil end
  if d < 4.4 then return "air" end
  local window = y % 9 > 4 and (x == 0 or z == 0)
  if window then return "ochre_froglight" end
  return ramp(wall, y / 26, x, y, z, 1.2)
end)
```

<br clear="right">

### What the agent gets

| Tool | What it does |
|---|---|
| `guide` | Teaches building craft (shape, depth, palettes, lighting) and the script reference |
| `blocks` | Finds blocks by name or by closest colour |
| `build` | Runs a script and reports mistakes with suggestions, such as "Close names: oak_planks" |
| `render` | Takes pictures from any angle, at eye height, cut open, by day, at sunset or at night |
| `facts` | Looks up exact drops, spawn odds and recipes in the game's own files |
| `test` | Runs a farm on a private Minecraft server and measures it |
| `export` | Writes `.schem` and `.litematic` files |

Stair corners, fences, walls, glass panes and doors connect by themselves, as they do in the game. Renders use the textures from your own copy of Minecraft, with real shadows and block light.

## Gallery

Every picture is a PandaBuild render of [`examples/spawn`](examples/spawn).

<table>
<tr>
<td width="50%" align="center"><img src="docs/arrival.webp" alt="The cathedral seen from the plaza where players arrive"><br><b>What players see when they join</b></td>
<td width="50%" align="center"><img src="docs/night.webp" alt="The plaza lit by lanterns at night"><br><b>The same plaza at night</b></td>
</tr>
<tr>
<td width="50%" align="center"><img src="docs/cathedral.webp" alt="Inside the cathedral, looking down the nave to a crystal altar"><br><b>Inside the cathedral</b></td>
<td width="50%" align="center"><img src="docs/village.webp" alt="A timber house beside a stream and a mossy stone wall"><br><b>A corner of the village</b></td>
</tr>
</table>

## Farms and redstone

<img src="docs/farms.webp" alt="A four-level sugar cane farm, and a cutaway showing its canes, pistons, observers and water" width="100%">

Agents can design farms too, from scratch. They get a [guide to how every common farm type works](FARMS.md) and the game's exact drop, spawn and recipe numbers, so they can **calculate the output before building**. PandaBuild then checks the farm by running them on a **real Minecraft server** on your computer. It pastes the farm into an empty world, adds a player, fast-forwards and reports:

- items per hour at every output, and whether the rate holds up
- what the farm uses up, and the experience it gives
- clogged hoppers, items left on the ground and blocks that broke
- redstone timing, tick by tick
- mobs that spawned where they shouldn't, or can't get out

```text
Use PandaBuild to design a sugar cane farm for my SMP, at least 1,000 per hour.
Our hoppers move an item every 16 ticks. Test it and show me the numbers.
```

Tests can use **your server's settings**: hopper speed, mob caps, simulation distance, game rules, or any other key in `spigot.yml`, `bukkit.yml` and Paper's world defaults. Point it at your server folder to copy them all.

Already have a farm as a `.schem`? Agents can load it, test it on your settings and use it as a starting point.

**Set it up:** download a [Paper](https://papermc.io/downloads/paper) jar for your version (1.21.4 or newer), then add the server to Claude Code with these settings:

```bash
claude mcp add --scope user pandabuild \
  --env PANDABUILD_SERVER=/path/to/paper.jar --env PANDABUILD_EULA=true \
  -- pandabuild mcp
```

`PANDABUILD_EULA=true` means you accept the [Minecraft EULA](https://aka.ms/MinecraftEULA). Paper needs Java 21, or Java 25 for Minecraft 26; set `PANDABUILD_JAVA` if that isn't your default `java`. If you added `pandabuild` before, run `claude mcp remove pandabuild -s user` first.

The test world is empty, so mob farms do better there than in a world with unlit caves nearby. Tests can run in any nether, end or overworld biome, and with a structure's own spawns, such as a fortress. Raids, trading and slime chunks can't be measured yet. The [redstone and testing guide](REDSTONE.md) has the details, and [`examples/farms`](examples/farms) has this farm and a mob tower.

## Paste it in game

- **WorldEdit or FAWE:** put the `.schem` in the plugin's `schematics` folder, then run `//schem load spawn` and `//paste -a`.
- **Litematica:** put the `.litematic` in `.minecraft/schematics` and load it from the Litematica menu.

WorldEdit pastes relative to the script's `0, 0, 0`. For the example, stand 64 blocks below where you want the plaza floor.

## Use it from the command line

```bash
git clone https://github.com/PandaScript-Studios/PandaBuild
cd PandaBuild
pandabuild build examples/spawn/main.luau \
  --view "yaw=25 pitch=20" --export spawn.schem --export spawn.litematic
```

| Command | What it does |
|---|---|
| `pandabuild build <script>` | Runs a script. Add `--view` for pictures and `--export` for files |
| `pandabuild blocks --near 7a6b5c` | Lists blocks closest to a colour |
| `pandabuild facts wither_skeleton` | Looks up drops, spawns and recipes |
| `pandabuild test <script>` | Runs a farm on a test server. Add `--set` for settings, `--config-from` for your server folder |
| `pandabuild guide` | Prints the guide that agents read. Add `--redstone` or `--farms` for the other two |
| `pandabuild mcp` | Starts the MCP server |

## Good to know

- **Quality depends on the AI model** and how many rounds you let it take. Naming a theme, a size and a few must-haves helps a lot.
- Renders show signs, banners, heads, chests and beds as plain boxes, and don't show entities such as item frames.
- No Minecraft files are included in this repository.

## Contributing

Issues and pull requests are welcome. Run the full test suite with:

```bash
cargo test --release -- --include-ignored
```

The ignored tests need a Minecraft jar, and one also needs the server settings above, so CI only runs the others.

---

<div align="center">

Made by [PandaScript](https://pandascript.dev) · [MIT licence](LICENSE) · Not affiliated with Mojang or Microsoft

</div>
