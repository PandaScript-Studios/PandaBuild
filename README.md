<div align="center">

<img src="docs/banner.webp" alt="The name PandaBuild in giant block letters above a floating island with a cathedral, cherry trees and portal islands" width="100%">

### Ask your AI agent for a Minecraft build. Get one you can paste into your world.

PandaBuild lets AI agents design spawns, terrain and working redstone farms, look at them,<br>
test them, and save them as `.schem` or `.litematic`.

[![CI](https://github.com/PandaScript-Studios/PandaBuild/actions/workflows/ci.yml/badge.svg)](https://github.com/PandaScript-Studios/PandaBuild/actions/workflows/ci.yml)
[![MIT licence](https://img.shields.io/badge/licence-MIT-2ea44f)](LICENSE)
[![Minecraft Java Edition](https://img.shields.io/badge/Minecraft-Java_Edition-62b47a)](#good-to-know)
[![Made with Rust](https://img.shields.io/badge/made_with-Rust-b7410e)](Cargo.toml)
[![Works over MCP](https://img.shields.io/badge/works_over-MCP-6f42c1)](https://modelcontextprotocol.io)

**[Get started](#get-started)** · [How it works](#how-it-works) · [Farms](#farms-that-are-tested-before-you-build-them) · [Gallery](#gallery) · [Paste it in game](#paste-it-in-game)

</div>

<table>
<tr>
<td width="50%" valign="top">
<img src="docs/harbour.webp" alt="A medieval harbour town on a floating island, with a lighthouse, ships and red roofs" width="100%">

**Builds that look designed**

> *"Make me a spawn for my server. Medieval harbour theme, 4 portals."*

</td>
<td width="50%" valign="top">
<img src="docs/kelp-farm.webp" alt="An automatic kelp farm with glass tanks, observers, redstone and hoppers" width="100%">

**Farms tested on a real server**

> *"Invent a kelp farm that smelts its own fuel. Test it and show me the rates."*

</td>
</tr>
</table>

**There are no preset buildings, trees or farms.** An AI agent chose every block in these pictures, including the letters at the top.

## Watch one come together

<div align="center">
<img src="docs/grow.webp" alt="The spawn island rising layer by layer as the camera circles it, from bare rock to a finished village and cathedral" width="100%">
</div>

This is the example spawn, about 780,000 blocks. Its full source is in [`examples/spawn`](examples/spawn).

## Get started

**1. Install it.** You need [Rust](https://rustup.rs) 1.89 or newer, a C++ compiler, and Minecraft Java Edition launched at least once.

```bash
cargo install --git https://github.com/PandaScript-Studios/PandaBuild
```

**2. Connect your agent.** For Claude Code:

```bash
claude mcp add --scope user pandabuild -- pandabuild mcp
```

<details>
<summary><b>Using another MCP client?</b></summary>

<br>

```json
{
  "mcpServers": {
    "pandabuild": { "command": "pandabuild", "args": ["mcp"] }
  }
}
```

If the client can't find `pandabuild`, use the full path: `~/.cargo/bin/pandabuild` with `~` written out.

</details>

**3. Start a new session and ask.**

```text
Use PandaBuild to make me a spawn for my server. Medieval harbour theme, 4 portals.
Show me renders as you go and keep improving it until it looks professional.
```

> [!IMPORTANT]
> **Match your server's version.** PandaBuild uses the newest Minecraft it finds in the official launcher, Prism or Modrinth. If your server is older, set `PANDABUILD_JAR` to that version's client `.jar`, so the build only uses blocks your server has.

Want farms too? They need [one more step](#set-up-farm-testing).

## How it works

```mermaid
flowchart LR
    A([You ask]) --> B[Agent writes<br/>a build script]
    B --> C[PandaBuild<br/>runs it]
    C --> D{Agent looks at<br/>the renders}
    D -- "fixes what looks weak" --> B
    D -- "happy with it" --> E([.schem or .litematic])
```

The agent does the designing. PandaBuild gives it hands and eyes: a fast script engine, a renderer that uses your own copy of Minecraft's textures, and a [guide to building well](GUIDE.md).

Scripts are written in [Luau](https://luau.org), a small, fast language. This one is the whole tower on the right:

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

<details>
<summary><b>The tools your agent gets</b></summary>

<br>

| Tool | What it does |
|---|---|
| `guide` | Teaches building craft, redstone and how each kind of farm works |
| `blocks` | Finds blocks by name or by closest colour |
| `build` | Runs a script and explains mistakes, such as "Close names: oak_planks" |
| `render` | Takes pictures from any angle, at eye height, cut open, by day, at sunset or at night |
| `facts` | Looks up exact drops, spawn odds and recipes in the game's own files |
| `test` | Runs a farm on a private Minecraft server and measures it |
| `export` | Writes `.schem` and `.litematic` files |

Stairs, fences, walls, glass panes, doors and redstone dust connect by themselves, as they do in the game.

</details>

## Farms that are tested before you build them

<img src="docs/farms.webp" alt="A four-level sugar cane farm, and a cutaway showing its canes, pistons, observers and water" width="100%">

**First the agent calculates.** It reads drops, spawn odds and recipes from the game's own files, and a [guide to how farms work](FARMS.md), so it can design new farms instead of copying old ones.

**Then it tests.** PandaBuild pastes the farm into a **real Minecraft server** running privately on your computer, adds a player and fast-forwards. This is part of the report for the [example farm](examples/farms/sugar-cane.luau) above:

```text
Ran 180.0 minutes of game time (216001 ticks) on paper-1.21.11-132 in 24 s

Per hour:
  storage: sugar_cane 321/h over the second half, 293/h over the whole run
Lying on the ground, older than a minute: sugar_cane 1. Most stacks at: (1 4 0) x1

Watched blocks over the first 200 ticks (tick: new state):
  dust: 0: power=0 | 2: power=15 | 4: power=0 | 42: power=15 | 44: power=0
```

| It also tells you | So you know |
|---|---|
| Clogged hoppers and stuck items | What to fix before you spend hours building |
| Items used up, and experience gained | What the farm costs to run and what else it gives |
| Where mobs end up | Which spots need light, or a way out |
| Rates with **your server's settings** | What to expect with your hopper speed, mob caps and game rules |

Tests run in any overworld, nether or end biome, and with a structure's own spawns, such as a fortress. Already have a farm? Agents can load your `.schem`, test it and improve on it.

### Set up farm testing

Download a [Paper](https://papermc.io/downloads/paper) jar for your version (1.21.4 or newer), then add PandaBuild again with two settings:

```bash
claude mcp remove pandabuild -s user
```

```bash
claude mcp add --scope user pandabuild \
  --env PANDABUILD_SERVER=/path/to/paper.jar --env PANDABUILD_EULA=true \
  -- pandabuild mcp
```

`PANDABUILD_EULA=true` means you accept the [Minecraft EULA](https://aka.ms/MinecraftEULA). Paper needs Java 21, or Java 25 for Minecraft 26. Set `PANDABUILD_JAVA` if that isn't your default `java`.

Then ask:

```text
Use PandaBuild to design a sugar cane farm for my SMP, at least 1,000 per hour.
Our hoppers move an item every 16 ticks. Test it and show me the numbers.
```

To match your server exactly, tell the agent where its folder is. PandaBuild copies the gameplay settings from there. The [testing guide](REDSTONE.md) has the details.

## Gallery

Every picture is a PandaBuild render, with real shadows and block light.

<table>
<tr>
<td width="50%" align="center"><img src="docs/arrival.webp" alt="A cathedral seen from the plaza where players arrive"><br><b>Arriving at the example spawn</b></td>
<td width="50%" align="center"><img src="docs/night.webp" alt="The same plaza lit by lanterns at night"><br><b>The same plaza at night</b></td>
</tr>
<tr>
<td width="50%" align="center"><img src="docs/harbour-gates.webp" alt="A harbour square with a lighthouse and four themed portal gates"><br><b>Portal gates in the harbour town</b></td>
<td width="50%" align="center"><img src="docs/village.webp" alt="A timber house beside a stream and a mossy stone wall"><br><b>A quiet corner of the village</b></td>
</tr>
<tr>
<td colspan="2" align="center"><img src="docs/cathedral.webp" alt="Inside the cathedral, looking down the nave to a crystal altar" width="100%"><br><b>Inside the cathedral</b></td>
</tr>
</table>

## Paste it in game

- **WorldEdit or FAWE:** put the `.schem` in the plugin's `schematics` folder, then run `//schem load spawn` and `//paste -a`.
- **Litematica:** put the `.litematic` in `.minecraft/schematics` and load it from the Litematica menu.

WorldEdit pastes relative to the script's `0, 0, 0`. For the example spawn, stand 64 blocks below where you want the plaza floor.

## Good to know

- **Better requests make better builds.** Name a theme, a rough size and a few must-haves, and let the agent take several rounds. The AI model you use matters too.
- **Some blocks look plain in renders.** Signs, banners, heads, chests and beds show as boxes, and entities such as item frames don't show at all.
- **Tested rates are a best case for mob farms.** The test world has no caves to compete for spawns. Raids, trading and slime chunks can't be measured yet.
- No Minecraft files are included in this repository.

<details>
<summary><b>Use it from the command line</b></summary>

<br>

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

</details>

<details>
<summary><b>Contribute</b></summary>

<br>

Issues and pull requests are welcome. Run the full test suite with:

```bash
cargo test --release -- --include-ignored
```

The ignored tests need a Minecraft jar, and one also needs the server settings above, so CI only runs the others.

</details>

---

<div align="center">

Made something with it? [Show us in an issue](https://github.com/PandaScript-Studios/PandaBuild/issues).

Made by [PandaScript](https://pandascript.dev) · [MIT licence](LICENSE) · Not affiliated with Mojang or Microsoft

</div>
