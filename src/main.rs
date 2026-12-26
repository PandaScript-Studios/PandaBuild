mod assets;
mod bench;
mod blocks;
mod export;
mod facts;
mod import;
mod mcp;
mod nbt;
mod render;
mod script;
mod world;

use anyhow::{Context, Result, bail};
use assets::Assets;
use clap::{Parser, Subcommand};
use render::{Scene, View};
use script::Build;
use std::path::PathBuf;
use std::rc::Rc;

#[derive(Parser)]
#[command(version, about = "Lets AI agents design, see and export Minecraft builds")]
struct Cli {
    /// Minecraft client jar to read blocks and textures from (default: the newest one installed)
    #[arg(long, global = true, env = "PANDABUILD_JAR")]
    jar: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Run a build script, then render and export it
    Build {
        script: PathBuf,
        /// Render a view, such as "yaw=45 pitch=30 time=night"; repeatable
        #[arg(short, long)]
        view: Vec<String>,
        /// Folder for rendered images
        #[arg(long, default_value = "out")]
        images: PathBuf,
        /// Write a .schem or .litematic file; repeatable
        #[arg(short, long)]
        export: Vec<PathBuf>,
    },
    /// Run a farm or redstone build on a private Minecraft server and measure it
    Test {
        script: PathBuf,
        #[command(flatten)]
        server: ServerArgs,
        /// Copy gameplay settings from this server folder (spigot.yml, bukkit.yml, Paper world defaults, server.properties)
        #[arg(long)]
        config_from: Option<PathBuf>,
        /// Change a setting, such as spigot:world-settings.default.ticks-per.hopper-transfer=8; repeatable
        #[arg(long = "set")]
        settings: Vec<String>,
        /// Game time to simulate
        #[arg(long, default_value_t = 60.0)]
        minutes: f64,
        /// Ticks to step through one by one, recording watched blocks (default: 200 if the script uses watch or at)
        #[arg(long)]
        trace: Option<u32>,
        /// World height of the script's y = 0
        #[arg(long, default_value_t = 64, allow_negative_numbers = true)]
        height: i32,
    },
    /// Search blocks by name or colour
    Blocks {
        #[arg(default_value = "")]
        search: String,
        /// Sort by closeness to a colour such as 7a6b5c
        #[arg(long)]
        near: Option<String>,
        #[arg(long, default_value_t = 40)]
        limit: usize,
    },
    /// Look up drops, spawns and recipes of a mob, block, item, biome, structure or loot table
    Facts { search: String },
    /// Print the building guide and script reference
    Guide {
        /// Print the guide to farms, redstone and testing instead
        #[arg(long)]
        redstone: bool,
        /// Print how each kind of farm works and how to calculate its output instead
        #[arg(long, conflicts_with = "redstone")]
        farms: bool,
    },
    /// Serve AI agents over MCP (stdio)
    Mcp {
        #[command(flatten)]
        server: ServerArgs,
    },
}

#[derive(clap::Args, Clone)]
pub struct ServerArgs {
    /// Minecraft server jar to test on, such as Paper
    #[arg(long, env = "PANDABUILD_SERVER")]
    server: Option<PathBuf>,
    /// Java to run it with
    #[arg(long, env = "PANDABUILD_JAVA", default_value = "java")]
    java: String,
    /// You accept the Minecraft EULA (https://aka.ms/MinecraftEULA)
    #[arg(long, env = "PANDABUILD_EULA")]
    accept_eula: bool,
}

impl ServerArgs {
    /// `trace` falls back to a short one when the script asks for something to happen or be recorded.
    pub fn options(&self, build: &Build, trace: Option<u32>) -> Result<bench::Options> {
        let busy = !build.world.watches.is_empty() || !build.actions.is_empty();
        Ok(bench::Options {
            server: self.server.clone().context(
                "testing needs a Minecraft server jar: download Paper from https://papermc.io/downloads and set PANDABUILD_SERVER to it",
            )?,
            java: self.java.clone(),
            eula: self.accept_eula,
            config_from: None,
            settings: vec![],
            minutes: 60.0,
            trace: trace.unwrap_or(if busy { 200 } else { 0 }),
            height: 64,
        })
    }
}

pub const FARM_GUIDE: &str = include_str!("../FARMS.md");
pub const REDSTONE_GUIDE: &str = include_str!("../REDSTONE.md");
pub const GUIDE: &str = include_str!("../GUIDE.md");

fn main() -> Result<()> {
    let cli = Cli::parse();
    let load = || Assets::load(cli.jar.clone()).map(Rc::new);
    match cli.command {
        Command::Guide { farms: true, .. } => println!("{FARM_GUIDE}"),
        Command::Guide { redstone: true, .. } => println!("{REDSTONE_GUIDE}"),
        Command::Guide { .. } => println!("{GUIDE}"),
        Command::Mcp { server } => mcp::serve(cli.jar, server)?,
        Command::Test {
            script,
            server,
            config_from,
            settings,
            minutes,
            trace,
            height,
        } => {
            let build = script::run_file(load()?, &script)?;
            println!("{}\n", script::summary(&build));
            let options = bench::Options {
                config_from,
                settings,
                minutes,
                height,
                ..server.options(&build, trace)?
            };
            println!("{}", bench::test(&build, &options)?);
        }
        Command::Facts { search } => println!("{}", facts::Data::load(&load()?.jar)?.find(&search)?),
        Command::Blocks { search, near, limit } => println!("{}", find_blocks(&*load()?, &search, near.as_deref(), limit)?),
        Command::Build {
            script,
            view,
            images,
            export,
        } => {
            let build = script::run_file(load()?, &script)?;
            println!("{}", script::summary(&build));
            if !view.is_empty() {
                std::fs::create_dir_all(&images)?;
                let stem = script.file_stem().context("script has no name")?.to_string_lossy();
                for (i, image) in render_views(&build, &view)?.into_iter().enumerate() {
                    let path = images.join(format!("{stem}-{}.png", i + 1));
                    image.save(&path)?;
                    println!("rendered {}", path.display());
                }
            }
            for path in export {
                export::export(&build, &path)?;
                println!("exported {}", path.display());
            }
        }
    }
    Ok(())
}

pub fn render_views(build: &Build, views: &[String]) -> Result<Vec<image::RgbImage>> {
    let views: Vec<_> = views.iter().map(|v| View::parse(v)).collect::<Result<_>>()?;
    let fluids = render::full_fluids(build)?;
    let textures = build.palette.assets.textures();
    let scene = Scene::new(build, &fluids, &textures)?;
    Ok(views.iter().map(|v| scene.render(v)).collect())
}

pub fn find_blocks(assets: &Assets, search: &str, near: Option<&str>, limit: usize) -> Result<String> {
    let target = match near {
        Some(hex) => {
            let hex = hex.trim_start_matches('#');
            if hex.len() != 6 {
                bail!("colours look like 7a6b5c");
            }
            Some(lab(assets::srgb(u32::from_str_radix(hex, 16)?)))
        }
        None => None,
    };
    let words: Vec<_> = search.split_whitespace().collect();
    let mut rows = vec![];
    for name in assets.block_names() {
        if !words.iter().all(|w| name.contains(w)) {
            continue;
        }
        let info = assets.info(&assets.parse(&name)?)?;
        if target.is_some() && info.variants.is_empty() {
            continue;
        }
        let distance = target.map_or(0.0, |t| {
            let c = lab(info.color);
            (0..3).map(|i| (c[i] - t[i]).powi(2)).sum::<f32>().sqrt()
        });
        let hex: String = info
            .color
            .iter()
            .map(|c| format!("{:02x}", (c.powf(1.0 / 2.2) * 255.0).round() as u8))
            .collect();
        let shape = if info.opaque {
            "cube"
        } else if info.full {
            "see-through cube"
        } else {
            "shaped"
        };
        let light = if info.light > 0 {
            format!(" light {}", info.light)
        } else {
            String::new()
        };
        let props: Vec<_> = assets
            .properties(&name)?
            .into_iter()
            .map(|(k, v)| format!("{k}={}", v.into_iter().collect::<Vec<_>>().join("|")))
            .collect();
        rows.push((distance, format!("{name} #{hex} {shape}{light} {}", props.join(" "))));
    }
    if rows.is_empty() {
        bail!("no block matches \"{search}\"");
    }
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    let total = rows.len();
    let mut out: Vec<_> = rows.into_iter().take(limit).map(|r| r.1.trim_end().to_string()).collect();
    if total > limit {
        out.push(format!("({} more)", total - limit));
    }
    Ok(out.join("\n"))
}

/// OKLab, where distance roughly matches how different two colours look.
fn lab(c: [f32; 3]) -> [f32; 3] {
    let l = (0.41222 * c[0] + 0.53633 * c[1] + 0.05145 * c[2]).cbrt();
    let m = (0.21190 * c[0] + 0.68070 * c[1] + 0.10740 * c[2]).cbrt();
    let s = (0.08830 * c[0] + 0.28172 * c[1] + 0.62998 * c[2]).cbrt();
    [
        0.21045 * l + 0.79362 * m - 0.00407 * s,
        1.97800 * l - 2.42859 * m + 0.45059 * s,
        0.02590 * l + 0.78277 * m - 0.80868 * s,
    ]
}

#[cfg(test)]
mod tests;
