//! Sets up and starts the private server a test runs on.

use super::Options;
use crate::export;
use crate::facts;
use crate::script::Build;
use crate::world::{AIR, Pos};
use anyhow::{Context, Result, bail};
use serde_json::{Map, Value, json};
use std::fs;
use std::io::Read;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, Once, PoisonError};
use std::time::{Duration, Instant};

const EMPTY_WORLD: &str = r#"{"layers":[],"biome":"minecraft:plains"}"#;
/// Commands per function file; the game stops a function after 65,536.
const CHECKS_PER_FILE: usize = 30_000;
/// Setting prefixes and the files they belong to.
const FILES: [(&str, &str); 3] = [
    ("spigot", "spigot.yml"),
    ("bukkit", "bukkit.yml"),
    ("paper", "config/paper-world-defaults.yml"),
];
/// Settings worth copying from a real server. The rest are about networking and access.
const GAMEPLAY: [&str; 5] = [
    "difficulty",
    "simulation-distance",
    "view-distance",
    "spawn-monsters",
    "max-chained-neighbor-updates",
];

/// The running server, kept where the handler for Ctrl-C can stop it too.
static RUNNING: Mutex<Option<Child>> = Mutex::new(None);

pub struct Server {
    pub folder: PathBuf,
    pub port: u16,
    pub rcon_port: u16,
    pub password: String,
    pub packets: Value,
    pub version: String,
    pub gamerules: Vec<String>,
    /// Held so that two tests never share the folder.
    _lock: fs::File,
}

impl Drop for Server {
    fn drop(&mut self) {
        stop();
    }
}

fn stop() {
    if let Some(mut process) = RUNNING.lock().unwrap_or_else(PoisonError::into_inner).take() {
        // The world is thrown away, so there is nothing to save. It may also have stopped by itself.
        let _ = process.kill();
        let _ = process.wait();
    }
}

pub fn start(build: &Build, options: &Options, containers: &[Pos]) -> Result<Server> {
    if !options.eula {
        bail!(
            "running a Minecraft server needs you to accept the Minecraft EULA (https://aka.ms/MinecraftEULA). If the user accepts it, they can set PANDABUILD_EULA=true"
        );
    }
    let jar = options
        .server
        .canonicalize()
        .with_context(|| format!("server jar {}", options.server.display()))?;
    let version = jar_version(&jar)?;
    let name = version["name"].as_str().context("the server jar has no version name")?;
    let assets = &build.palette.assets;
    if assets.data_version as i64 > version["world_version"].as_i64().unwrap_or(0) {
        bail!(
            "the build uses Minecraft {} but the test server is {name}. Set PANDABUILD_JAR to a {name} client jar",
            assets.version
        );
    }

    let stem = jar.file_stem().context("the server jar has no name")?.to_string_lossy();
    let folder = cache_folder()?.join(format!("{stem}-{}", fs::metadata(&jar)?.len()));
    fs::create_dir_all(&folder)?;
    let lock = fs::File::create(folder.join("lock"))?;
    if lock.try_lock().is_err() {
        bail!("another test is already running on this server version");
    }
    if !folder.join("packets.json").exists() {
        first_run(&jar, &folder, &options.java, &version)?;
    }
    let mut packets: Value = serde_json::from_slice(&fs::read(folder.join("packets.json"))?)?;
    packets["protocol"] = version["protocol_version"].clone();

    let gamerules = configure(&folder, options)?;
    let _ = fs::remove_dir_all(folder.join("world"));
    let pack = folder.join("world/datapacks/pandabuild");
    data_pack(build, options.height, containers, &pack, &version)?;
    if let Some((biome, structure)) = &build.biome {
        surroundings(&folder, biome, structure.as_deref(), &pack.join("data/minecraft"))?;
    }
    let password: String = format!("{:032x}", rand_seed()?);
    let (port, rcon_port) = free_ports()?;
    write_properties(&folder, options, port, rcon_port, &password)?;
    launch(&jar, &folder, &options.java)?;
    Ok(Server {
        folder,
        port,
        rcon_port,
        password,
        packets,
        version: stem.into_owned(),
        gamerules,
        _lock: lock,
    })
}

fn cache_folder() -> Result<PathBuf> {
    let home = std::env::home_dir().context("no home folder")?;
    Ok(if cfg!(target_os = "macos") {
        home.join("Library/Caches/pandabuild")
    } else if cfg!(windows) {
        home.join("AppData/Local/pandabuild")
    } else {
        home.join(".cache/pandabuild")
    })
}

fn jar_version(jar: &Path) -> Result<Value> {
    let mut zip = zip::ZipArchive::new(fs::File::open(jar)?)?;
    let mut text = String::new();
    zip.by_name("version.json")
        .with_context(|| format!("{} is not a Minecraft server jar", jar.display()))?
        .read_to_string(&mut text)?;
    Ok(serde_json::from_str(&text)?)
}

fn rand_seed() -> Result<u128> {
    use std::hash::{BuildHasher, Hasher, RandomState};
    let half = || RandomState::new().build_hasher().finish() as u128;
    Ok(half() << 64 | half())
}

fn free_ports() -> Result<(u16, u16)> {
    let (a, b) = (TcpListener::bind("127.0.0.1:0")?, TcpListener::bind("127.0.0.1:0")?);
    Ok((a.local_addr()?.port(), b.local_addr()?.port()))
}

/// Starts the server once with its own defaults, to learn its settings and packet numbers.
fn first_run(jar: &Path, folder: &Path, java: &str, version: &Value) -> Result<()> {
    let needed = version["java_version"].as_i64().unwrap_or(21);
    let output = Command::new(java)
        .arg("-version")
        .output()
        .with_context(|| format!("running {java}; set PANDABUILD_JAVA to a Java {needed} or newer"))?;
    let text = String::from_utf8_lossy(&output.stderr).into_owned();
    let found = text
        .split('"')
        .nth(1)
        .and_then(|v| v.split(['.', '-']).next()?.parse::<i64>().ok());
    if found.is_none_or(|v| v < needed) {
        bail!(
            "this server needs Java {needed} or newer; set PANDABUILD_JAVA. {java} is: {}",
            text.lines().next().unwrap_or("unknown")
        );
    }

    fs::write(folder.join("eula.txt"), "eula=true\n")?;
    let (port, rcon_port) = free_ports()?;
    fs::write(
        folder.join("server.properties"),
        fixed_properties(port, rcon_port, "first-run"),
    )?;
    launch(jar, folder, java)?;
    stop();
    for (_, file) in FILES {
        if folder.join(file).exists() {
            let to = folder.join("defaults").join(file);
            fs::create_dir_all(to.parent().context("no folder")?)?;
            fs::copy(folder.join(file), to)?;
        }
    }
    fs::copy(folder.join("server.properties"), folder.join("defaults/server.properties"))?;

    // Paper keeps the original server, which holds the data generator, in its cache.
    let original = fs::read_dir(folder.join("cache"))
        .ok()
        .and_then(|mut d| d.find_map(|f| f.ok().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "jar"))));
    let reports = folder.join("reports");
    fs::create_dir_all(&reports)?;
    let output = Command::new(java)
        .current_dir(&reports)
        .arg("-DbundlerMainClass=net.minecraft.data.Main")
        .arg("-jar")
        .arg(original.as_deref().unwrap_or(jar))
        .args(["--reports", "--output", "out"])
        .output()?;
    let packets = reports.join("out/reports/packets.json");
    if !packets.exists() {
        bail!(
            "could not read this server's packet list: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    fs::copy(packets, folder.join("packets.json"))?;
    fs::remove_dir_all(reports)?;
    Ok(())
}

fn fixed_properties(port: u16, rcon_port: u16, password: &str) -> String {
    let world = EMPTY_WORLD.replace(':', "\\:");
    format!(
        "server-ip=127.0.0.1\nserver-port={port}\nenable-rcon=true\nrcon.port={rcon_port}\nrcon.password={password}\nbroadcast-rcon-to-ops=false\nonline-mode=false\nenforce-secure-profile=false\nwhite-list=false\nnetwork-compression-threshold=-1\nallow-flight=true\nmax-tick-time=-1\nspawn-protection=0\nlevel-name=world\nlevel-type=minecraft\\:flat\ngenerator-settings={world}\ngenerate-structures=false\nenable-query=false\nenable-status=true\npause-when-empty-seconds=-1\n"
    )
}

fn launch(jar: &Path, folder: &Path, java: &str) -> Result<()> {
    static HANDLER: Once = Once::new();
    HANDLER.call_once(|| {
        ctrlc::set_handler(|| {
            stop();
            std::process::exit(130);
        })
        .expect("nothing else handles Ctrl-C");
    });
    let log = folder.join("console.log");
    let out = fs::File::create(&log)?;
    let process = Command::new(java)
        .current_dir(folder)
        .args(["-Xmx2G", "-jar"])
        .arg(jar)
        .arg("--nogui")
        .stdin(Stdio::null())
        .stderr(out.try_clone()?)
        .stdout(out)
        .spawn()
        .with_context(|| format!("starting {java}"))?;
    *RUNNING.lock().unwrap_or_else(PoisonError::into_inner) = Some(process);
    let started = Instant::now();
    loop {
        let text = String::from_utf8_lossy(&fs::read(&log)?).into_owned();
        if text.contains("RCON running on") && text.contains("Done (") {
            return Ok(());
        }
        let stopped = match RUNNING.lock().unwrap_or_else(PoisonError::into_inner).as_mut() {
            Some(process) => process.try_wait()?.is_some(),
            None => true,
        };
        if stopped || started.elapsed() > Duration::from_secs(180) {
            stop();
            let tail: Vec<_> = text.lines().rev().take(25).collect();
            let tail: Vec<_> = tail.into_iter().rev().collect();
            bail!("the test server didn't start:\n{}", tail.join("\n"));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Applies the user's settings and returns the game rules, which are set once the world exists.
fn configure(folder: &Path, options: &Options) -> Result<Vec<String>> {
    let mut gamerules = vec![];
    let mut configs = vec![];
    for (prefix, file) in FILES {
        let defaults = folder.join("defaults").join(file);
        if !defaults.exists() {
            continue;
        }
        let theirs = options.config_from.as_ref().map(|f| f.join(file)).filter(|f| f.exists());
        let defaults = read_yaml(&defaults)?;
        let mut config = theirs.map_or(Ok(defaults.clone()), |f| read_yaml(&f))?;
        if prefix == "spigot" {
            // Behind a proxy the server would refuse the test player.
            config["settings"]["bungeecord"] = false.into();
        }
        configs.push((prefix, file, defaults, config));
    }
    if let Some(from) = &options.config_from
        && !from.join("server.properties").exists()
    {
        bail!("{} has no server.properties, so it isn't a server folder", from.display());
    }
    for setting in &options.settings {
        let (target, value) = setting.split_once('=').with_context(|| format!("\"{setting}\" has no ="))?;
        let (prefix, path) = target
            .split_once(':')
            .with_context(|| format!("\"{setting}\" must start with spigot:, paper:, bukkit:, server: or gamerule:"))?;
        match prefix {
            "gamerule" => gamerules.push(format!("{path} {value}")),
            "server" => {
                let known = fs::read_to_string(folder.join("defaults/server.properties"))?;
                if !known.lines().any(|l| l.split('=').next() == Some(path))
                    || fixed_properties(0, 0, "").contains(&format!("{path}="))
                {
                    bail!("server.properties has no setting \"{path}\" that a test can change");
                }
            }
            _ => {
                let Some((_, file, defaults, config)) = configs.iter_mut().find(|c| c.0 == prefix) else {
                    bail!("this server has no {prefix} settings");
                };
                set(defaults, config, path, serde_yaml_ng::from_str(value)?).with_context(|| format!("in {file}"))?;
            }
        }
    }
    for (_, file, _, config) in configs {
        // Every JSON document is also valid YAML.
        fs::write(folder.join(file), serde_json::to_string_pretty(&config)?)?;
    }
    Ok(gamerules)
}

fn read_yaml(path: &Path) -> Result<Value> {
    serde_yaml_ng::from_str(&fs::read_to_string(path)?).with_context(|| format!("reading {}", path.display()))
}

/// Sets a dotted path that must exist in the server's defaults, so typos don't pass silently.
fn set(defaults: &Value, config: &mut Value, path: &str, value: Value) -> Result<()> {
    let (mut known, mut at) = (defaults, config);
    for key in path.split('.') {
        known = known.get(key).with_context(|| {
            let options: Vec<_> = known.as_object().into_iter().flat_map(Map::keys).cloned().collect();
            format!("there is no \"{key}\" in \"{path}\". Known here: {}", options.join(", "))
        })?;
        if !at.is_object() {
            *at = json!({});
        }
        at = &mut at[key];
    }
    *at = value;
    Ok(())
}

fn write_properties(folder: &Path, options: &Options, port: u16, rcon_port: u16, password: &str) -> Result<()> {
    let mut text = String::new();
    if let Some(from) = &options.config_from {
        for line in fs::read_to_string(from.join("server.properties"))?.lines() {
            if line.split_once('=').is_some_and(|(k, _)| GAMEPLAY.contains(&k)) {
                text += &format!("{line}\n");
            }
        }
    }
    for setting in options.settings.iter().filter_map(|s| s.strip_prefix("server:")) {
        text += &format!("{setting}\n");
    }
    // Later lines win.
    text += &fixed_properties(port, rcon_port, password);
    Ok(fs::write(folder.join("server.properties"), text)?)
}

pub fn check_files(build: &Build) -> usize {
    build.world.cells().len().div_ceil(CHECKS_PER_FILE)
}

/// Makes the test world an empty one of the given biome, in the dimension it belongs to.
///
/// The main world is replaced rather than moving the player, so everything else works the same everywhere.
fn surroundings(folder: &Path, biome: &str, structure: Option<&str>, data: &Path) -> Result<()> {
    // The server unpacks its own jar, with the game's data, on its first run.
    let jars = fs::read_dir(folder.join("versions"))?.filter_map(|d| fs::read_dir(d.ok()?.path()).ok());
    let jar = jars
        .flatten()
        .find_map(|f| f.ok().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "jar")))
        .context("the server has no unpacked jar")?;
    let mut zip = zip::ZipArchive::new(fs::File::open(jar)?)?;
    let mut read = |path: &str| -> Result<Option<Value>> {
        match zip.by_name(&format!("data/minecraft/{path}.json")) {
            Ok(mut file) => {
                let mut text = String::new();
                file.read_to_string(&mut text)?;
                Ok(Some(serde_json::from_str(&text)?))
            }
            Err(zip::result::ZipError::FileNotFound) => Ok(None),
            Err(e) => Err(e.into()),
        }
    };
    let mut own = read(&format!("worldgen/biome/{biome}"))?.with_context(|| format!("no biome is called \"{biome}\""))?;
    let id = format!("minecraft:{biome}");
    let mut dimension = "overworld";
    for (tag, name) in [("is_nether", "the_nether"), ("is_end", "the_end")] {
        let members = read(&format!("tags/worldgen/biome/{tag}"))?.with_context(|| format!("no biome tag {tag}"))?;
        if members["values"].as_array().is_some_and(|v| v.contains(&json!(id))) {
            dimension = name;
        }
    }
    // As the main world, the end would get a dragon.
    let mut kind = read(&format!("dimension_type/{dimension}"))?.with_context(|| format!("no dimension type {dimension}"))?;
    if kind["has_ender_dragon_fight"] == true {
        kind["has_ender_dragon_fight"] = false.into();
        fs::create_dir_all(data.join("dimension_type"))?;
        fs::write(data.join(format!("dimension_type/{dimension}.json")), kind.to_string())?;
    }
    // Mobs pick a height up to the highest block, which in the nether is the bedrock roof.
    let layers = match dimension {
        "the_nether" => json!([{"block": "minecraft:air", "height": 127}, {"block": "minecraft:bedrock", "height": 1}]),
        _ => json!([]),
    };
    let world = json!({
        "type": format!("minecraft:{dimension}"),
        "generator": {"type": "minecraft:flat", "settings": {"layers": layers, "biome": id}},
    });
    fs::create_dir_all(data.join("dimension"))?;
    fs::write(data.join("dimension/overworld.json"), world.to_string())?;
    if let Some(structure) = structure {
        let found = read(&format!("worldgen/structure/{structure}"))?
            .with_context(|| format!("no structure is called \"{structure}\""))?;
        let spawns = found["spawn_overrides"].as_object().filter(|s| !s.is_empty());
        for (category, list) in spawns.with_context(|| format!("{structure} has no spawns of its own"))? {
            facts::natural_spawns(&mut own)[category] = list["spawns"].clone();
        }
        fs::create_dir_all(data.join("worldgen/biome"))?;
        fs::write(data.join(format!("worldgen/biome/{biome}.json")), own.to_string())?;
    }
    Ok(())
}

/// The build as a structure, plus functions that find blocks which are no longer what was placed.
fn data_pack(build: &Build, height: i32, containers: &[Pos], folder: &Path, version: &Value) -> Result<()> {
    let data = folder.join("data/pandabuild");
    for sub in ["structure", "function", "tags/entity_type"] {
        fs::create_dir_all(data.join(sub))?;
    }
    let pack = &version["pack_version"];
    let format = if pack["data"].is_null() {
        &pack["data_major"]
    } else {
        &pack["data"]
    };
    let meta = json!({"pack": {"description": "", "pack_format": format, "min_format": format, "max_format": format}});
    fs::write(folder.join("pack.mcmeta"), meta.to_string())?;
    export::structure(build, &data.join("structure/build.nbt"))?;
    let copy = |name: &str, i: usize, p: Pos| {
        let at = format!("~{} ~{} ~{}", p[0], p[1], p[2]);
        format!(
            "data remove storage pandabuild:test {name}{i}\ndata modify storage pandabuild:test {name}{i} set from block {at} Items\n"
        )
    };
    let mut outputs = String::new();
    for (i, (p, _)) in build.world.outputs.iter().enumerate() {
        outputs += &copy("output", i, *p);
        // Emptied each time, so a full chest never stops the farm.
        outputs += &format!("data modify block ~{} ~{} ~{} Items set value []\n", p[0], p[1], p[2]);
    }
    fs::write(data.join("function/outputs.mcfunction"), outputs)?;
    let all: String = containers.iter().enumerate().map(|(i, &p)| copy("container", i, p)).collect();
    fs::write(data.join("function/containers.mcfunction"), all)?;
    for (i, (ticks, command)) in build.repeats.iter().enumerate() {
        let text = format!("schedule function pandabuild:repeat{i} {ticks}t\nexecute positioned 0 {height} 0 run {command}\n");
        fs::write(data.join(format!("function/repeat{i}.mcfunction")), text)?;
    }
    for (i, cells) in build.world.cells().chunks(CHECKS_PER_FILE).enumerate() {
        let mut text = String::new();
        for (j, &(p, id)) in cells.iter().enumerate().filter(|(_, c)| c.1 > AIR) {
            text += &format!(
                "execute unless block ~{} ~{} ~{} {} run data modify storage pandabuild:test bad append value {}\n",
                p[0],
                p[1],
                p[2],
                build.palette.states[id as usize].name,
                i * CHECKS_PER_FILE + j
            );
        }
        fs::write(data.join(format!("function/check{i}.mcfunction")), text)?;
    }
    Ok(())
}
