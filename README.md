# PandaBuild

PandaBuild lets AI agents design Minecraft builds, look at them, improve them and export them as `.litematic` or `.schem` files.

![A floating island spawn with a cathedral, village, cherry trees and portals](docs/skyhaven.png)

Ask your agent for something like "make me a spawn for my server". The agent makes every design decision: it writes a build script, looks at renders of the result, and fixes what looks weak. PandaBuild runs the script, draws the pictures with real Minecraft textures and writes the files. It contains no preset buildings, trees or styles, so the result depends on the AI model you use and how many rounds you let it take.

| | |
|---|---|
| ![View from the spawn point](docs/arrival.png) | ![The plaza at night](docs/night.png) |

These pictures are PandaBuild renders of [`examples/spawn`](examples/spawn), written by an AI agent.

## Install

You need [Rust](https://rustup.rs) 1.89 or newer, a C++ compiler, and Minecraft Java Edition launched at least once. Textures are read from your own copy of the game and none are included here.

```bash
cargo install --git https://github.com/PandaScript-Studios/PandaBuild
```

Add it to Claude Code:

```bash
claude mcp add pandabuild -- pandabuild mcp
```

Other MCP clients take the same command:

```json
{ "mcpServers": { "pandabuild": { "command": "pandabuild", "args": ["mcp"] } } }
```

PandaBuild uses the newest Minecraft version it finds in the official launcher, Prism or Modrinth. Files should match your server's version, so if the server is older, set `PANDABUILD_JAR` to that version's client `.jar`.

## Use it without MCP

```bash
pandabuild build examples/spawn/main.luau --view "yaw=25 pitch=20" --export spawn.schem --export spawn.litematic
```

`pandabuild guide` prints the script reference and building advice that agents read. `pandabuild blocks --near 7a6b5c` lists blocks by colour.

## Paste the result

- **WorldEdit or FAWE:** put the `.schem` in the plugin's `schematics` folder, then `//schem load spawn` and `//paste -a`. It pastes relative to the script's `0, 0, 0`, so for the example, stand 64 blocks below where you want the plaza floor.
- **Litematica:** put the `.litematic` in `.minecraft/schematics`.

## Limits

- Signs, banners, heads and chests export without text, patterns or contents.
- Entities such as item frames and armour stands aren't supported.
- Renders show chests, beds, signs, heads and banners as plain boxes.

## Development

```bash
cargo test --release -- --include-ignored
```

The ignored tests need a Minecraft jar, so CI only runs the others.

Licensed under [MIT](LICENSE). Not affiliated with Mojang or Microsoft.
