//! Model Context Protocol over stdio: one JSON-RPC message per line.

use crate::assets::Assets;
use crate::script::{self, Build};
use crate::{FARM_GUIDE, GUIDE, REDSTONE_GUIDE, ServerArgs, bench, export, facts, find_blocks, render, render_views};
use anyhow::{Context, Result, bail};
use base64::Engine;
use serde_json::{Value, json};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;

const PROTOCOLS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

struct Server {
    jar: Option<PathBuf>,
    test_server: ServerArgs,
    assets: Option<Rc<Assets>>,
    facts: Option<facts::Data>,
    build: Option<Build>,
}

pub fn serve(jar: Option<PathBuf>, test_server: ServerArgs) -> Result<()> {
    let mut server = Server {
        jar,
        test_server,
        assets: None,
        facts: None,
        build: None,
    };
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(message) => server.handle(&message),
            Err(e) => Some(json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": e.to_string()}})),
        };
        if let Some(reply) = reply {
            writeln!(out, "{reply}")?;
            out.flush()?;
        }
    }
    Ok(())
}

impl Server {
    /// Notifications have no id and get no reply.
    fn handle(&mut self, message: &Value) -> Option<Value> {
        let id = message.get("id")?;
        let params = &message["params"];
        let result = match message["method"].as_str().unwrap_or_default() {
            "initialize" => {
                let asked = params["protocolVersion"].as_str().unwrap_or_default();
                json!({
                    "protocolVersion": if PROTOCOLS.contains(&asked) { asked } else { PROTOCOLS[0] },
                    "capabilities": {"tools": {}},
                    "serverInfo": {"name": "pandabuild", "version": env!("CARGO_PKG_VERSION")},
                    "instructions": "Design Minecraft builds by writing Luau scripts, look at the renders, fix what is weak, then export. Call guide before the first build, and guide with topics redstone and farms before a farm or redstone build. Calculate a farm's output with facts, then check it with test.",
                })
            }
            "ping" => json!({}),
            "tools/list" => json!({"tools": tools()}),
            "tools/call" => match self.call(params["name"].as_str().unwrap_or_default(), &params["arguments"]) {
                Ok(content) => json!({"content": content}),
                Err(e) => json!({"content": [text(format!("{e:#}"))], "isError": true}),
            },
            other => {
                return Some(
                    json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": format!("unknown method {other}")}}),
                );
            }
        };
        Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
    }

    fn assets(&mut self) -> Result<Rc<Assets>> {
        if self.assets.is_none() {
            self.assets = Some(Rc::new(Assets::load(self.jar.clone())?));
        }
        self.assets.clone().context("assets failed to load")
    }

    fn call(&mut self, tool: &str, args: &Value) -> Result<Vec<Value>> {
        let strings = |key: &str| -> Vec<String> {
            args[key]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_str().map(String::from))
                .collect()
        };
        match tool {
            "guide" => Ok(vec![text(
                match args["topic"].as_str() {
                    Some("redstone") => REDSTONE_GUIDE,
                    Some("farms") => FARM_GUIDE,
                    _ => GUIDE,
                }
                .into(),
            )]),
            "blocks" => {
                let limit = args["limit"].as_u64().unwrap_or(40) as usize;
                let found = find_blocks(
                    &*self.assets()?,
                    args["search"].as_str().unwrap_or(""),
                    args["near"].as_str(),
                    limit,
                )?;
                Ok(vec![text(found)])
            }
            "facts" => {
                let jar = self.assets()?.jar.clone();
                if self.facts.is_none() {
                    self.facts = Some(facts::Data::load(&jar)?);
                }
                let facts = self.facts.as_ref().context("game data failed to load")?;
                Ok(vec![text(facts.find(args["search"].as_str().unwrap_or(""))?)])
            }
            "build" => {
                let assets = self.assets()?;
                let build = match (args["path"].as_str(), args["source"].as_str()) {
                    (Some(path), None) => script::run_file(assets, Path::new(path))?,
                    (None, Some(source)) => script::run(assets, source, "script", None)?,
                    _ => bail!("give either path or source"),
                };
                let mut content = vec![text(script::summary(&build))];
                let build = self.build.insert(build);
                content.extend(images(build, &strings("views"))?);
                Ok(content)
            }
            "render" => images(self.build.as_ref().context("run build first")?, &strings("views")),
            "test" => {
                let build = self.build.as_ref().context("run build first")?;
                let defaults = self.test_server.options(build, args["trace"].as_u64().map(|t| t as u32))?;
                let options = bench::Options {
                    config_from: args["config_from"].as_str().map(PathBuf::from),
                    settings: strings("settings"),
                    minutes: args["minutes"].as_f64().unwrap_or(defaults.minutes),
                    height: args["height"].as_i64().map_or(defaults.height, |h| h as i32),
                    ..defaults
                };
                Ok(vec![text(bench::test(build, &options)?)])
            }
            "export" => {
                let build = self.build.as_ref().context("run build first")?;
                let paths = strings("paths");
                if paths.is_empty() {
                    bail!("give at least one path");
                }
                for path in &paths {
                    export::export(build, Path::new(path))?;
                }
                Ok(vec![text(format!("exported {}", paths.join(", ")))])
            }
            _ => bail!("unknown tool {tool}"),
        }
    }
}

fn text(s: String) -> Value {
    json!({"type": "text", "text": s})
}

fn images(build: &Build, views: &[String]) -> Result<Vec<Value>> {
    if views.is_empty() {
        return Ok(vec![]);
    }
    render_views(build, views)?
        .into_iter()
        .map(|image| {
            let mut png = std::io::Cursor::new(vec![]);
            image.write_to(&mut png, image::ImageFormat::Png)?;
            let data = base64::engine::general_purpose::STANDARD.encode(png.into_inner());
            Ok(json!({"type": "image", "mimeType": "image/png", "data": data}))
        })
        .collect()
}

fn tools() -> Value {
    let views = json!({"type": "array", "items": {"type": "string"}, "description": render::VIEW_HELP});
    json!([
        {
            "name": "guide",
            "description": "How to design a professional looking build, and the full script reference. Read this before writing a script. For redstone, read the redstone topic too, and for farms also the farms topic: how every kind of farm works and how to calculate its output.",
            "inputSchema": {"type": "object", "properties": {
                "topic": {"type": "string", "enum": ["building", "redstone", "farms"], "description": "Default building"},
            }},
        },
        {
            "name": "blocks",
            "description": "Search blocks by name or by closeness to a colour, to put together a palette. Lists each block's average colour, shape, light and properties.",
            "inputSchema": {"type": "object", "properties": {
                "search": {"type": "string", "description": "Words the name must contain"},
                "near": {"type": "string", "description": "Hex colour to sort by, such as 7a6b5c"},
                "limit": {"type": "integer", "description": "Default 40"},
            }},
        },
        {
            "name": "facts",
            "description": "Look up exact numbers in the game's own files: average drops (plain and with Looting or Fortune III), where a mob spawns and with what odds, a biome's or structure's spawn list, and recipes that make or use an item. Use it to calculate a farm's output instead of relying on memory.",
            "inputSchema": {"type": "object", "properties": {
                "search": {"type": "string", "description": "One name, such as wither_skeleton, wheat, bone_meal, basalt_deltas, fortress or piglin_bartering"},
            }, "required": ["search"]},
        },
        {
            "name": "build",
            "description": "Run a Luau build script from scratch. Returns size and block counts, plus a picture for each view. Keep scripts in files (path) so parts can be edited and included separately.",
            "inputSchema": {"type": "object", "properties": {
                "path": {"type": "string", "description": "Absolute path to a script file"},
                "source": {"type": "string", "description": "Script text, when there is no file"},
                "views": views,
            }},
        },
        {
            "name": "render",
            "description": "Look at the last build from other angles without running it again.",
            "inputSchema": {"type": "object", "properties": {"views": views}, "required": ["views"]},
        },
        {
            "name": "test",
            "description": "Run the last build on a private, real Minecraft server and report what it does: items per hour at each output, items used up, experience, clogged containers, items left on the ground, blocks that broke, and tick-by-tick changes of watched blocks. Use it on every farm and redstone build. Takes about a minute.",
            "inputSchema": {"type": "object", "properties": {
                "minutes": {"type": "number", "description": "Game time to simulate, default 60"},
                "settings": {"type": "array", "items": {"type": "string"}, "description": "Server settings to match the user's server, as file:path=value, such as spigot:world-settings.default.ticks-per.hopper-transfer=8, spigot:world-settings.default.hopper-amount=1, paper:..., bukkit:spawn-limits.monsters=70, server:simulation-distance=10 or gamerule:randomTickSpeed=3 (gamerule:random_tick_speed=3 since 1.21.11)"},
                "config_from": {"type": "string", "description": "Folder of the user's own server, to copy its gameplay settings from"},
                "trace": {"type": "integer", "description": "Ticks to step through one by one while recording watched blocks. Default 200 if the script uses watch or at, else 0"},
                "height": {"type": "integer", "description": "World height of the script's y = 0, default 64. Mob farms are faster lower down"},
            }},
        },
        {
            "name": "export",
            "description": "Save the last build as .schem (WorldEdit, FAWE) or .litematic (Litematica).",
            "inputSchema": {"type": "object", "properties": {
                "paths": {"type": "array", "items": {"type": "string"}, "description": "Absolute output paths ending in .schem or .litematic"},
            }, "required": ["paths"]},
        },
    ])
}
